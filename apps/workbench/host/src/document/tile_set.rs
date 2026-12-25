//! Writes the change of a TileSet that Godot made on a copy: lines of the
//! TileSet and of its sources, a source that comes or goes, and the files
//! they use. A large atlas changes thousands of lines at once.

use super::{ExternalFile, external, owner_section, plan_new_sub_resource, span, write_property};
use gdsyntax::resource::{self, AstNode, Section};
use serde::Deserialize;
use std::collections::HashMap;

/// One line of a TileSet or of a source.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Line {
    name: String,
    /// The value Godot read, or none when it is the default.
    before: Option<String>,
    /// The line held a resource, which has no text of its own here.
    #[serde(default)]
    held: bool,
    /// The value to write. Without one, nor a `from`, the line goes.
    after: Option<String>,
    /// The line whose resource this one takes, once a layer before it left.
    #[serde(default)]
    from: String,
}

/// A part of a change. `new` stands for the source the change adds.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Step {
    Lines {
        resource: String,
        #[serde(default)]
        new: bool,
        changes: Vec<Line>,
        order: Vec<String>,
    },
    New {
        property: String,
        class: String,
        order: Vec<String>,
    },
    File {
        resource: String,
        new: bool,
        property: String,
        path: String,
        #[serde(rename = "type")]
        class: String,
        uid: String,
        order: Vec<String>,
    },
    Drop {
        property: String,
    },
}

/// The text with a change of the TileSet `set`: a sub-resource, or empty for
/// the `[resource]` of a file.
pub(super) fn apply(source: &str, set: &str, steps: &[Step]) -> Result<String, String> {
    let mut text = source.to_owned();
    let mut added = String::new();
    let owner = |resource: &str, new: bool, added: &str| if new { added.to_owned() } else { resource.to_owned() };
    for step in steps {
        text = match step {
            Step::Lines { resource, new, changes, order } => write_lines(&text, &owner(resource, *new, &added), changes, order)?,
            Step::New { property, class, order } => {
                let text = plan_new_sub_resource(&text, "", set, property, class, order)?;
                let value = value_of(&owner_section(&text, "", set)?, property).ok_or("La nouvelle source n’est pas dans le TileSet.")?;
                added = value.split('"').nth(1).unwrap_or_default().to_owned();
                text
            }
            Step::File { resource, new, property, path, class, uid, order } => {
                let file = ExternalFile { kind: class, uid, path };
                external::plan(&text, "", &owner(resource, *new, &added), property, Some(&file), false, order)?.text
            }
            Step::Drop { property } => {
                let section = owner_section(&text, "", set)?;
                let value = value_of(&section, property).ok_or("Cette source n’est pas dans le fichier.")?;
                external::drop_unused(write_property(&text, &section, property, Some(&value), None, &[])?, &value)
            }
        };
    }
    if resource::parse(&text).has_errors() {
        return Err("Impossible de générer un fichier valide avec ce TileSet.".into());
    }
    Ok(text)
}

fn value_of(section: &Section, property: &str) -> Option<String> {
    section.properties().find(|entry| entry.key() == property)?.value().map(|value| value.syntax().text().to_string())
}

/// Writes every line at once: the section is read and built only one time.
fn write_lines(text: &str, owner: &str, changes: &[Line], order: &[String]) -> Result<String, String> {
    let section = owner_section(text, "", owner)?;
    let whole = span(&section);
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let header = text[whole.start..].find('\n').map_or(text.len(), |offset| whole.start + offset + 1);
    // Each line with what comes before it, such as a comment.
    let mut lines: Vec<(String, String)> = Vec::new();
    let mut stored: HashMap<String, String> = HashMap::new();
    let mut last = header;
    for entry in section.properties() {
        let value = entry.value().ok_or("Valeur illisible.")?.syntax().text().to_string();
        let end = span(&entry).end;
        let end = text[end..].find('\n').map_or(text.len(), |offset| end + offset + 1);
        let key = entry.key().to_owned();
        if stored.insert(key.clone(), value).is_some() {
            return Err("Une propriété apparaît plusieurs fois dans la section.".into());
        }
        lines.push((key, text[last..end].to_owned()));
        last = end;
    }
    if let Some(line) = lines.last_mut().filter(|line| !line.1.ends_with('\n')) {
        line.1 += newline;
    }
    let mut written: HashMap<&str, Option<String>> = HashMap::new();
    let mut gone = Vec::new();
    for change in changes {
        let current = stored.get(&change.name);
        if let (Some(current), Some(before)) = (current, &change.before)
            && current != before
        {
            return Err("Le TileSet du fichier diffère de celui que Godot a chargé. Il reste intact.".into());
        }
        if change.held && current.is_none() {
            return Err("Une ressource du TileSet n’est pas dans le fichier. Il reste intact.".into());
        }
        gone.extend(current.filter(|_| change.held).cloned());
        let after = match (&change.after, change.from.as_str()) {
            (None, "") => None,
            (None, from) => Some(stored.get(from).ok_or("Une ressource du TileSet n’est pas dans le fichier. Il reste intact.")?.clone()),
            (Some(after), _) => Some(after.clone()),
        };
        written.insert(&change.name, after);
    }
    lines.retain_mut(|(key, line)| match written.remove(key.as_str()) {
        None => true,
        Some(None) => false,
        Some(Some(after)) => {
            // The value goes to the end of the entry: only what comes before the name stays.
            let start = line.find(&format!("{key} =")).unwrap_or(0);
            *line = format!("{}{key} = {after}{newline}", &line[..start]);
            true
        }
    });
    // New lines from the last to the first, so that each finds the one after it.
    let ranks: HashMap<&str, usize> = order.iter().enumerate().map(|(rank, name)| (name.as_str(), rank)).collect();
    let mut new: Vec<(usize, &str, String)> =
        written.into_iter().filter_map(|(name, after)| Some((ranks.get(name).copied().unwrap_or(usize::MAX), name, after?))).collect();
    new.sort();
    let mut merged = Vec::with_capacity(lines.len() + new.len());
    let mut new = new.into_iter().peekable();
    for (key, line) in lines {
        if let Some(rank) = ranks.get(key.as_str()) {
            while let Some((_, name, after)) = new.next_if(|next| next.0 < *rank) {
                merged.push(format!("{name} = {after}{newline}"));
            }
        }
        merged.push(line);
    }
    merged.extend(new.map(|(_, name, after)| format!("{name} = {after}{newline}")));
    let mut output = text.to_owned();
    let mut body = merged.concat();
    if !text[..header].ends_with('\n') {
        body.insert_str(0, newline);
    }
    output.replace_range(header..last, &body);
    for value in gone {
        output = external::drop_unused(output, &value);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://tiles.png\" id=\"1_tiles\"]\n\n[sub_resource type=\"OccluderPolygon2D\" id=\"Occluder_a\"]\npolygon = PackedVector2Array(0, 0, 1, 0, 1, 1)\n\n[sub_resource type=\"OccluderPolygon2D\" id=\"Occluder_b\"]\npolygon = PackedVector2Array(0, 0, 2, 0, 2, 2)\n\n[sub_resource type=\"TileSetAtlasSource\" id=\"Atlas_a\"]\ntexture = ExtResource(\"1_tiles\")\n0:0/0 = 0\n0:0/0/occlusion_layer_0/polygon_0/polygon = SubResource(\"Occluder_a\")\n0:0/0/occlusion_layer_1/polygon_0/polygon = SubResource(\"Occluder_b\")\n1:0/0 = 0\n\n[sub_resource type=\"TileSet\" id=\"TileSet_a\"]\nocclusion_layer_0/light_mask = 1\nocclusion_layer_1/light_mask = 1\nsources/0 = SubResource(\"Atlas_a\")\n\n[node name=\"Ground\" type=\"TileMapLayer\" unique_id=1]\ntile_set = SubResource(\"TileSet_a\")\n";

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn line(name: &str, before: Option<&str>, after: Option<&str>) -> Line {
        Line { name: name.into(), before: before.map(Into::into), after: after.map(Into::into), ..Default::default() }
    }

    fn lines(resource: &str, changes: Vec<Line>, order: &[&str]) -> Step {
        Step::Lines { resource: resource.into(), new: false, changes, order: names(order) }
    }

    #[test]
    fn puts_new_lines_where_godot_writes_them() {
        let order = ["texture", "texture_region_size", "0:0/0", "0:0/0/terrain_set", "0:0/0/terrain", "0:0/0/occlusion_layer_0/polygon_0/polygon", "1:0/0", "2:0/0"];
        let changes = vec![
            line("2:0/0", None, Some("0")),
            line("0:0/0/terrain", None, Some("1")),
            line("0:0/0/terrain_set", None, Some("0")),
            line("texture_region_size", None, Some("Vector2i(8, 8)")),
        ];
        let text = apply(SCENE, "TileSet_a", &[lines("Atlas_a", changes, &order)]).unwrap();
        assert!(text.contains("texture = ExtResource(\"1_tiles\")\ntexture_region_size = Vector2i(8, 8)\n0:0/0 = 0\n0:0/0/terrain_set = 0\n0:0/0/terrain = 1\n0:0/0/occlusion_layer_0"));
        assert!(text.contains("\n1:0/0 = 0\n2:0/0 = 0\n\n[sub_resource type=\"TileSet\""), "{text}");
        let back = vec![
            line("2:0/0", Some("0"), None),
            line("0:0/0/terrain", Some("1"), None),
            line("0:0/0/terrain_set", Some("0"), None),
            line("texture_region_size", Some("Vector2i(8, 8)"), None),
        ];
        assert_eq!(apply(&text, "TileSet_a", &[lines("Atlas_a", back, &order)]).unwrap(), SCENE);
        assert!(apply(SCENE, "TileSet_a", &[lines("Atlas_a", vec![line("1:0/0", Some("1"), None)], &order)]).is_err(), "another value in the file");
    }

    #[test]
    fn a_layer_that_goes_leaves_its_resources_to_the_next() {
        let name = |layer: usize| format!("0:0/0/occlusion_layer_{layer}/polygon_0/polygon");
        let changes = vec![
            Line { name: name(0), held: true, from: name(1), ..Default::default() },
            Line { name: name(1), held: true, ..Default::default() },
        ];
        let steps = [lines("TileSet_a", vec![line("occlusion_layer_1/light_mask", Some("1"), None)], &[]), lines("Atlas_a", changes, &[])];
        let text = apply(SCENE, "TileSet_a", &steps).unwrap();
        assert!(text.contains("occlusion_layer_0/polygon_0/polygon = SubResource(\"Occluder_b\")\n1:0/0"));
        assert!(!text.contains("Occluder_a") && !text.contains("occlusion_layer_1"), "{text}");
    }

    #[test]
    fn adds_and_drops_a_source_with_its_file() {
        let add = [
            Step::New { property: "sources/1".into(), class: "TileSetAtlasSource".into(), order: names(&["sources/0", "sources/1"]) },
            Step::File {
                resource: String::new(),
                new: true,
                property: "texture".into(),
                path: "res://walls.png".into(),
                class: "Texture2D".into(),
                uid: "uid://walls".into(),
                order: names(&["texture", "0:0/0"]),
            },
            Step::Lines { resource: String::new(), new: true, changes: vec![line("0:0/0", None, Some("0"))], order: names(&["texture", "0:0/0"]) },
        ];
        let text = apply(SCENE, "TileSet_a", &add).unwrap();
        let id = text.split("sources/1 = SubResource(\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
        let file = text.split("path=\"res://walls.png\" id=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(text.contains(&format!("[sub_resource type=\"TileSetAtlasSource\" id=\"{id}\"]\ntexture = ExtResource(\"{file}\")\n0:0/0 = 0\n\n[sub_resource type=\"TileSet\"")), "{text}");
        assert_eq!(apply(&text, "TileSet_a", &[Step::Drop { property: "sources/1".into() }]).unwrap(), SCENE);
        let empty = apply(SCENE, "TileSet_a", &[Step::Drop { property: "sources/0".into() }]).unwrap();
        assert!(!empty.contains("Atlas_a") && !empty.contains("Occluder") && !empty.contains("ext_resource"), "{empty}");
    }
}
