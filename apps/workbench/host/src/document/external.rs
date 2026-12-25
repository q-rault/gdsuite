//! A resource file of the project in a property, such as a texture in a
//! material: its `[ext_resource]` line, reused or added where Godot writes it,
//! and the sections the edit leaves unused, which Godot drops when it saves.

use super::{SceneChange, SceneOperation, library::new_id, owner_section, span, sub_resource, write_property};
use gdsyntax::resource::{self, Section};

/// What Godot answers for a file dropped on a property.
pub struct ExternalFile<'a> {
    /// The type Godot writes, such as `Texture2D`.
    pub kind: &'a str,
    /// `uid://…`, or empty when the file has none.
    pub uid: &'a str,
    /// `res://stage/tiles_albedo.webp`.
    pub path: &'a str,
}

/// Finds the `[ext_resource]` line of a file, or adds one: the text, its id,
/// and whether it is new. `place_external` moves a new line once it is used.
pub(super) fn declare(text: &str, file: &ExternalFile) -> Result<(String, String, bool), String> {
    if !file.path.starts_with("res://") || file.path.contains(['"', '\\', '\n']) {
        return Err("Ce chemin de fichier n’est pas valide.".into());
    }
    if file.kind.is_empty() || !file.kind.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        return Err("Ce type de ressource n’est pas valide.".into());
    }
    if file.uid.contains(['"', '\\', '\n']) {
        return Err("Cet identifiant de fichier n’est pas valide.".into());
    }
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let externals: Vec<&Section> = sections.iter().filter(|section| section.name().as_deref() == Some("ext_resource")).collect();
    let named = |field: &str, value: &str| externals.iter().find(|section| section.field_str(field).as_deref() == Some(value));
    // A file moved outside of Godot keeps its uid.
    let found = named("path", file.path).or_else(|| named("uid", file.uid).filter(|_| !file.uid.is_empty()));
    if let Some(id) = found.and_then(|section| section.field_str("id")) {
        return Ok((text.to_owned(), id, false));
    }
    let id = new_id(&sections, &(externals.len() + 1).to_string(), file.path);
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let uid = if file.uid.is_empty() { String::new() } else { format!(" uid=\"{}\"", file.uid) };
    let line = format!("[ext_resource type=\"{}\"{uid} path=\"{}\" id=\"{id}\"]{newline}", file.kind, file.path);
    // Read before any section that uses it; its place is settled once it is used.
    let at = match externals.last() {
        Some(last) => line_end(text, span(*last).end),
        None => {
            let first = sections
                .iter()
                .find(|section| matches!(section.name().as_deref(), Some("sub_resource" | "node" | "resource")))
                .ok_or("La scène n’a pas de nœud.")?;
            span(first).start
        }
    };
    let line = if externals.is_empty() { format!("{line}{newline}") } else { line };
    let mut output = text.to_owned();
    output.insert_str(at, &line);
    Ok((output, id, true))
}

/// Puts a file in a property of a node or of an embedded resource, or empties
/// the property. `stored` is whether Godot loaded a value from the scene.
/// In a resource file, an empty `path` and `owner` name its `[resource]`.
pub(super) fn plan(
    text: &str,
    path: &str,
    owner: &str,
    property: &str,
    file: Option<&ExternalFile>,
    stored: bool,
    order: &[String],
) -> Result<SceneChange, String> {
    let section_of = |text: &str| owner_section(text, path, owner);
    let section = section_of(text)?;
    let mut entries = section.properties().filter(|entry| entry.key() == property);
    let current = entries.next().map(|entry| entry.value().map(|value| span(&value)).ok_or("Valeur illisible.")).transpose()?;
    if entries.next().is_some() {
        return Err("Cette propriété apparaît plusieurs fois dans la section.".into());
    }
    if current.is_some() != stored {
        return Err("La valeur du fichier diffère de celle que Godot a chargée. Le nœud reste intact.".into());
    }
    let before = current.map(|range| text[range].to_owned());
    let mut output = text.to_owned();
    let mut added = None;
    let after = match file {
        None => None,
        Some(file) => {
            let (declared, id, new) = declare(&output, file)?;
            output = declared;
            added = new.then(|| id.clone());
            Some(format!("ExtResource(\"{id}\")"))
        }
    };
    let section = section_of(&output)?;
    output = write_property(&output, &section, property, before.as_deref(), after.as_deref(), order)?;
    if let Some(id) = added {
        output = place_external(output, &id)?;
    }
    // The value it replaced may be used nowhere else now: Godot would not save it.
    if let Some(before) = &before {
        output = drop_unused(output, before);
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide avec ce fichier.".into());
    }
    let selection = vec![path.to_owned()];
    Ok(SceneChange { text: output, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None })
}

/// Saves an embedded resource as a file of the project, as Godot's "Save As":
/// every use of `[sub_resource id=…]` names the new `[ext_resource]` instead,
/// and the sub-resource, now in the file, leaves the scene.
pub(super) fn save_as(text: &str, path: &str, embedded: &str, file: &ExternalFile) -> Result<SceneChange, String> {
    sub_resource(text, embedded)?;
    let (mut output, id, new) = declare(text, file)?;
    if !new {
        return Err("La scène utilise déjà ce fichier.".into());
    }
    let old = format!("SubResource(\"{embedded}\")");
    output = output.replace(&old, &format!("ExtResource(\"{id}\")"));
    output = drop_unused(output, &old);
    output = place_external(output, &id)?;
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide avec ce fichier.".into());
    }
    let selection = vec![path.to_owned()];
    Ok(SceneChange { text: output, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None })
}

/// Gives one property its own copy of an embedded resource that others share,
/// as Godot's "Make Unique": the copy keeps the same properties under a new id.
pub(super) fn make_unique(text: &str, path: &str, owner: &str, property: &str, embedded: &str, order: &[String]) -> Result<SceneChange, String> {
    let shared = sub_resource(text, embedded)?;
    let old = format!("SubResource(\"{embedded}\")");
    if text.matches(&old).count() < 2 {
        return Err("Cette ressource n’est pas partagée.".into());
    }
    let class = shared.field_str("type").ok_or("Type de ressource illisible.")?;
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let id = new_id(&sections, &class, &format!("{path}/{property}/unique"));
    let range = span(&shared);
    let header = span(&shared.header().ok_or("En-tête de ressource introuvable.")?);
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let copy = format!(
        "{}{}{newline}{newline}",
        text[header.clone()].replace(&format!("id=\"{embedded}\""), &format!("id=\"{id}\"")),
        &text[header.end..range.end]
    );
    // Declared before it is written, then moved where Godot meets it.
    let mut output = text.to_owned();
    output.insert_str(range.start, &copy);
    let section = owner_section(&output, path, owner)?;
    output = write_property(&output, &section, property, Some(&old), Some(&format!("SubResource(\"{id}\")")), order)?;
    output = place_sub_resource(output, &id)?;
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide avec cette copie.".into());
    }
    let selection = vec![path.to_owned()];
    Ok(SceneChange { text: output, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None })
}

/// Whether Godot writes the resource met at `other` before the one met at
/// `used`: a resource comes after those it uses, else they keep their order.
fn written_before(other: &[usize], used: &[usize]) -> bool {
    !used.starts_with(other) && (other.starts_with(used) || other < used)
}

/// Godot writes a sub-resource once it has met it and what it uses: after the
/// last sub-resource met before it.
pub(super) fn place_sub_resource(mut text: String, id: &str) -> Result<String, String> {
    let parsed = resource::parse(&text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let position = sections.iter().position(|section| section.name().as_deref() == Some("sub_resource") && section.field_str("id").as_deref() == Some(id));
    let position = position.ok_or("La copie de la ressource a disparu.")?;
    let Some(used) = first_use(&text, &sections, &format!("SubResource(\"{id}\")"), 0) else {
        // Its owner is unused itself: the place before the owner is right.
        return Ok(text);
    };
    let subs: Vec<usize> = (0..sections.len()).filter(|index| sections[*index].name().as_deref() == Some("sub_resource")).collect();
    // None for a resource nothing uses, which Godot would drop: its place says nothing.
    let earlier = |index: usize| {
        let other = sections[index].field_str("id")?;
        first_use(&text, &sections, &format!("SubResource(\"{other}\")"), 0).map(|other| written_before(&other, &used))
    };
    let others = || subs.iter().copied().filter(|index| *index != position);
    // The section that should follow the new one.
    let next = match others().rev().find(|index| earlier(*index) == Some(true)) {
        Some(index) => index + 1 + usize::from(index + 1 == position),
        None => others().find(|index| earlier(*index) == Some(false)).unwrap_or(position),
    };
    if next == position + 1 || next == position {
        return Ok(text);
    }
    let start = span(&sections[position]).start;
    let end = sections.get(position + 1).map_or(text.len(), |section| span(section).start);
    let target = sections.get(next).map_or(text.len(), |section| span(section).start);
    let block = text[start..end].to_owned();
    if target > start {
        text.insert_str(target, &block);
        text.replace_range(start..end, "");
    } else {
        text.replace_range(start..end, "");
        text.insert_str(target, &block);
    }
    Ok(text)
}

/// The offset just after the line that holds `offset`.
fn line_end(text: &str, offset: usize) -> usize {
    text[offset..].find('\n').map_or(text.len(), |relative| offset + relative + 1)
}

/// Where Godot meets a reference when it saves the scene: nodes in order, and a
/// resource the scene embeds where its own first use is. None when unused.
/// In a resource file, its `[resource]` plays the part of the nodes. Godot
/// goes through the properties of a resource by name, not as it writes them.
pub(super) fn first_use(text: &str, sections: &[Section], reference: &str, depth: usize) -> Option<Vec<usize>> {
    if depth > 32 {
        return None;
    }
    text.match_indices(reference)
        .filter_map(|(at, _)| {
            let section = sections.iter().find(|section| span(*section).contains(&at))?;
            let by_name = || {
                let entry = section.properties().find(|entry| span(entry).contains(&at))?;
                let name = entry.key().to_owned();
                Some([section.properties().filter(|other| other.key() < name).count(), at])
            };
            match section.name().as_deref() {
                Some("node") => Some(vec![at]),
                Some("resource") => Some(by_name()?.to_vec()),
                Some("sub_resource") => {
                    let id = section.field_str("id")?;
                    let mut key = first_use(text, sections, &format!("SubResource(\"{id}\")"), depth + 1)?;
                    key.extend(by_name()?);
                    Some(key)
                }
                _ => None,
            }
        })
        .min()
}

/// Godot writes external resources in the order it meets them: the new line
/// goes after the last one met before it. Lines Godot itself would move stay.
pub(super) fn place_external(mut text: String, id: &str) -> Result<String, String> {
    let parsed = resource::parse(&text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let externals: Vec<&Section> = sections.iter().filter(|section| section.name().as_deref() == Some("ext_resource")).collect();
    let added = externals
        .iter()
        .find(|section| section.field_str("id").as_deref() == Some(id))
        .ok_or("La ligne du nouveau fichier a disparu.")?;
    let used = first_use(&text, &sections, &format!("ExtResource(\"{id}\")"), 0).ok_or("Le nouveau fichier n’est pas utilisé.")?;
    let earlier = externals.iter().rev().find(|section| {
        section.field_str("id").as_deref() != Some(id)
            && section
                .field_str("id")
                .and_then(|other| first_use(&text, &sections, &format!("ExtResource(\"{other}\")"), 0))
                .is_some_and(|other| other < used)
    });
    let (start, end) = (span(*added).start, line_end(&text, span(*added).end));
    let target = match earlier {
        Some(earlier) => line_end(&text, span(*earlier).end),
        None => span(externals[0]).start,
    };
    if target == start || target == end {
        return Ok(text);
    }
    let line = text[start..end].to_owned();
    if target > start {
        text.insert_str(target, &line);
        text.replace_range(start..end, "");
    } else {
        text.replace_range(start..end, "");
        text.insert_str(target, &line);
    }
    Ok(text)
}

/// Removes the ext_resource and sub_resource sections a replaced value named,
/// once nothing uses them, and in turn what they alone used.
pub(super) fn drop_unused(mut text: String, value: &str) -> String {
    let mut pending = references(value);
    while let Some((kind, id)) = pending.pop() {
        if text.contains(&format!("{kind}(\"{id}\")")) {
            continue;
        }
        let parsed = resource::parse(&text);
        let name = if kind == "ExtResource" { "ext_resource" } else { "sub_resource" };
        let Some(section) = parsed.file().sections().find(|section| section.name().as_deref() == Some(name) && section.field_str("id").as_deref() == Some(id.as_str())) else {
            continue;
        };
        let range = span(&section);
        let inner = text[range.clone()].to_owned();
        let (start, end) = (range.start, line_end(&text, range.end));
        text.replace_range(start..end, "");
        // A section between two blank lines leaves one of them.
        if text[start..].starts_with('\n') && text[..start].ends_with("\n\n") {
            text.remove(start);
        }
        pending.extend(references(&inner));
    }
    text
}

/// The `ExtResource("…")` and `SubResource("…")` a value names.
pub(super) fn references(value: &str) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    for kind in ["ExtResource", "SubResource"] {
        let opening = format!("{kind}(\"");
        for (at, _) in value.match_indices(&opening) {
            if let Some(id) = value[at + opening.len()..].split('"').next() {
                found.push((kind, id.to_owned()));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://stage.gd\" id=\"1_abcde\"]\n[ext_resource type=\"ArrayMesh\" path=\"res://floor.res\" id=\"2_floor\"]\n\n[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_red\"]\nalbedo_color = Color(1, 0, 0, 1)\n\n[node name=\"Stage\" type=\"Node3D\" unique_id=1]\nscript = ExtResource(\"1_abcde\")\n\n[node name=\"Floor\" type=\"MeshInstance3D\" parent=\".\" unique_id=2]\nmaterial_override = SubResource(\"StandardMaterial3D_red\")\nmesh = ExtResource(\"2_floor\")\n";

    #[test]
    fn writes_a_file_where_godot_meets_it_and_drops_what_it_replaces() {
        let texture = ExternalFile { kind: "Texture2D", uid: "uid://tiles", path: "res://tiles.webp" };
        let order = ["albedo_color".to_owned(), "albedo_texture".to_owned()];
        // A texture in the embedded material is met with the material, before the mesh.
        let change = plan(SCENE, "Floor", "StandardMaterial3D_red", "albedo_texture", Some(&texture), false, &order).unwrap();
        let id = change.text.split("path=\"res://tiles.webp\" id=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
        assert!(id.starts_with("3_"), "{id}");
        assert!(
            change.text.contains(&format!(
                "id=\"1_abcde\"]\n[ext_resource type=\"Texture2D\" uid=\"uid://tiles\" path=\"res://tiles.webp\" id=\"{id}\"]\n[ext_resource type=\"ArrayMesh\""
            )),
            "{}",
            change.text
        );
        assert!(change.text.contains(&format!("albedo_color = Color(1, 0, 0, 1)\nalbedo_texture = ExtResource(\"{id}\")\n\n[node")), "{}", change.text);

        // A material file replaces the embedded one, which nothing uses any more, nor its texture.
        let material = ExternalFile { kind: "Material", uid: "", path: "res://coin.tres" };
        let order = ["material_override".to_owned(), "mesh".to_owned()];
        let replaced = plan(&change.text, "Floor", "", "material_override", Some(&material), true, &order).unwrap();
        assert!(!replaced.text.contains("sub_resource") && !replaced.text.contains("tiles.webp"), "{}", replaced.text);
        let material_id = replaced.text.split("path=\"res://coin.tres\" id=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
        assert!(
            replaced.text.starts_with(&format!(
                "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://stage.gd\" id=\"1_abcde\"]\n[ext_resource type=\"Material\" path=\"res://coin.tres\" id=\"{material_id}\"]\n[ext_resource type=\"ArrayMesh\" path=\"res://floor.res\" id=\"2_floor\"]\n\n[node name=\"Stage\""
            )),
            "{}",
            replaced.text
        );

        // Emptying the property drops its line and the file's line.
        let emptied = plan(&replaced.text, "Floor", "", "material_override", None, true, &order).unwrap();
        assert_eq!(emptied.text, SCENE.replace("[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_red\"]\nalbedo_color = Color(1, 0, 0, 1)\n\n", "").replace("material_override = SubResource(\"StandardMaterial3D_red\")\n", ""));
        // In a file Godot would order otherwise, the new line follows the last one met before it.
        let unsorted = "[gd_scene format=3]\n\n[ext_resource type=\"ArrayMesh\" path=\"res://floor.res\" id=\"1_floor\"]\n[ext_resource type=\"Shader\" path=\"res://sky.gdshader\" id=\"2_sky\"]\n\n[sub_resource type=\"ShaderMaterial\" id=\"ShaderMaterial_sky\"]\nshader = ExtResource(\"2_sky\")\n\n[node name=\"Stage\" type=\"Node3D\" unique_id=1]\n\n[node name=\"Sky\" type=\"MeshInstance3D\" parent=\".\" unique_id=2]\nmaterial_override = SubResource(\"ShaderMaterial_sky\")\n\n[node name=\"Floor\" type=\"MeshInstance3D\" parent=\".\" unique_id=3]\nmesh = ExtResource(\"1_floor\")\n";
        let order = ["material_overlay".to_owned(), "mesh".to_owned()];
        let overlay = plan(unsorted, "Floor", "", "material_overlay", Some(&material), false, &order).unwrap();
        assert!(overlay.text.contains("id=\"2_sky\"]\n[ext_resource type=\"Material\" path=\"res://coin.tres\""), "{}", overlay.text);
        // The file must hold what Godot loaded.
        assert!(plan(SCENE, "Floor", "", "material_override", None, false, &order).is_err());
    }

    #[test]
    fn a_resource_comes_after_those_it_uses() {
        assert!(written_before(&[10, 4], &[10]) && !written_before(&[10], &[10, 4]));
        assert!(written_before(&[8], &[10, 4]) && !written_before(&[12, 1], &[10, 4]) && written_before(&[10, 3], &[10, 4]));
        // The new texture belongs to the second material: it goes between the two.
        let scene = "[gd_scene format=3]\n\n[sub_resource type=\"GradientTexture1D\" id=\"T\"]\n\n[sub_resource type=\"Sky\" id=\"A\"]\n\n[sub_resource type=\"ORMMaterial3D\" id=\"B\"]\nalbedo_texture = SubResource(\"T\")\n\n[node name=\"W\" type=\"Node\"]\na = SubResource(\"A\")\nb = SubResource(\"B\")\n";
        let placed = place_sub_resource(scene.to_owned(), "T").unwrap();
        let at = |id: &str| placed.find(&format!("id=\"{id}\"")).unwrap();
        assert!(at("A") < at("T") && at("T") < at("B"), "{placed}");
    }

    #[test]
    fn resources_of_a_resource_go_by_the_name_of_their_property() {
        let scene = |first: &str, second: &str| format!("[gd_scene format=3]\n\n{first}{second}[sub_resource type=\"StandardMaterial3D\" id=\"M\"]\nroughness_texture = SubResource(\"R\")\nalbedo_texture = SubResource(\"A\")\n\n[node name=\"N\" type=\"MeshInstance3D\"]\nmaterial = SubResource(\"M\")\n");
        let block = |id: &str| format!("[sub_resource type=\"GradientTexture1D\" id=\"{id}\"]\n\n");
        assert_eq!(place_sub_resource(scene(&block("R"), &block("A")), "R").unwrap(), scene(&block("A"), &block("R")));
        assert_eq!(place_sub_resource(scene(&block("A"), &block("R")), "R").unwrap(), scene(&block("A"), &block("R")));
    }

    #[test]
    fn makes_a_shared_resource_unique_and_saves_one_as_a_file() {
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"ArrayMesh\" path=\"res://floor.res\" id=\"1_floor\"]\n\n[sub_resource type=\"Environment\" id=\"Environment_sky\"]\nbackground_mode = 2\n\n[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_green\"]\nalbedo_color = Color(0, 1, 0, 1)\n\n[node name=\"Stage\" type=\"Node3D\" unique_id=1]\n\n[node name=\"World\" type=\"WorldEnvironment\" parent=\".\" unique_id=2]\nenvironment = SubResource(\"Environment_sky\")\n\n[node name=\"A\" type=\"MeshInstance3D\" parent=\".\" unique_id=3]\nmaterial_override = SubResource(\"StandardMaterial3D_green\")\nmesh = ExtResource(\"1_floor\")\n\n[node name=\"B\" type=\"MeshInstance3D\" parent=\".\" unique_id=4]\nmaterial_override = SubResource(\"StandardMaterial3D_green\")\n";
        let order = ["material_override".to_owned(), "mesh".to_owned()];
        // B's copy is met after A's material, so it follows it.
        let unique = plan_unique(scene, "B", &order);
        let id = unique.text.split("material_override = SubResource(\"").nth(2).unwrap().split('"').next().unwrap().to_owned();
        assert_ne!(id, "StandardMaterial3D_green");
        assert!(
            unique.text.contains(&format!("albedo_color = Color(0, 1, 0, 1)\n\n[sub_resource type=\"StandardMaterial3D\" id=\"{id}\"]\nalbedo_color = Color(0, 1, 0, 1)\n\n[node name=\"Stage\"")),
            "{}",
            unique.text
        );
        // A's copy is met first: it goes before the shared one, which B keeps.
        let first = plan_unique(scene, "A", &order);
        let id = first.text.split("material_override = SubResource(\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
        assert!(first.text.contains(&format!("background_mode = 2\n\n[sub_resource type=\"StandardMaterial3D\" id=\"{id}\"]")), "{}", first.text);
        assert!(make_unique(&first.text, "A", "", "material_override", &id, &order).is_err(), "a resource used once is unique already");

        // Saving the shared material names the file in both nodes, and the sub-resource goes.
        let file = ExternalFile { kind: "StandardMaterial3D", uid: "uid://green", path: "res://green.tres" };
        let saved = save_as(scene, "A", "StandardMaterial3D_green", &file).unwrap();
        let ext = saved.text.split("path=\"res://green.tres\" id=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
        assert!(!saved.text.contains("StandardMaterial3D_green") && saved.text.matches(&format!("ExtResource(\"{ext}\")")).count() == 2, "{}", saved.text);
        // Met in A before the mesh, its line goes before the mesh's.
        assert!(saved.text.starts_with(&format!("[gd_scene format=3]\n\n[ext_resource type=\"StandardMaterial3D\" uid=\"uid://green\" path=\"res://green.tres\" id=\"{ext}\"]\n[ext_resource type=\"ArrayMesh\"")), "{}", saved.text);
        assert!(saved.text.contains("background_mode = 2\n\n[node name=\"Stage\""), "{}", saved.text);
    }

    fn plan_unique(scene: &str, node: &str, order: &[String]) -> SceneChange {
        make_unique(scene, node, "", "material_override", "StandardMaterial3D_green", order).unwrap()
    }

    #[test]
    fn rejects_a_file_godot_did_not_load() {
        let order = ["material_override".to_owned(), "mesh".to_owned()];
        assert!(plan(SCENE, "Floor", "", "material_override", None, false, &order).is_err());
    }
}
