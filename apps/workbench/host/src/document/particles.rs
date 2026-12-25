//! Writes what Godot made of 2D particles in a scene of its own, the donor:
//! a material with the points of an image, or a node of the other class.

use super::clipboard::{Brought, bring_resources, rename_references};
use super::external::{drop_unused, place_external, place_sub_resource, references};
use super::{SceneChange, SceneOperation, find_scene_node, is_local_section, main_resource, scene_node_path, span, sub_resource, write_property};
use gdsyntax::resource::{self, AstNode, Section};

/// Bytes in base64 need a file that says so, as Godot writes it.
fn follow_format(mut text: String, donor: &str) -> String {
    let line = |text: &str| text.lines().next().unwrap_or_default().to_owned();
    if line(donor).contains("format=4")
        && let Some(at) = line(&text).find("format=3")
    {
        text.replace_range(at..at + "format=3".len(), "format=4");
    }
    text
}

fn finish(Brought { mut text, added, ids }: Brought, donor: &str, replaced: &str) -> Result<String, String> {
    for id in added {
        text = place_external(text, &id)?;
    }
    // In the order Godot wrote them: each finds the ones it follows.
    let mut placed: Vec<(Option<usize>, &String)> =
        ids.iter().filter(|((kind, _), _)| kind == "SubResource").map(|((_, old), id)| (donor.find(&format!(" id=\"{old}\"")), id)).collect();
    placed.sort();
    for (_, id) in placed {
        text = place_sub_resource(text, id)?;
    }
    let text = follow_format(drop_unused(text, replaced), donor);
    if resource::parse(&text).has_errors() {
        return Err("Impossible de générer un fichier valide avec ces particules.".into());
    }
    Ok(text)
}

fn donor_sections(donor: &str) -> Vec<Section> {
    resource::parse(donor).file().sections().collect()
}

/// The text with the node `path` as the only node of `donor`, under its own
/// name and with its children.
fn convert(source: &str, scene: &str, path: &str, donor: &str) -> Result<String, String> {
    let sections = donor_sections(donor);
    let made = sections.iter().find(|section| scene_node_path(section).as_deref() == Some(".")).ok_or("Godot n’a pas pu convertir ces particules.")?;
    let class = made.field_str("type").ok_or("Godot n’a pas pu convertir ces particules.")?;
    let node = find_scene_node(source, path)?;
    if !is_local_section(&node) {
        return Err("Ce nœud est hérité ou vient d’une scène instanciée : sa classe ne change pas ici.".into());
    }
    if node.property("script").is_some() {
        return Err("Retirez d’abord le script de ce nœud : il est écrit pour l’autre classe.".into());
    }
    let lines = |section: &Section, kept: &dyn Fn(&str) -> bool| -> Vec<String> {
        section.properties().filter(|entry| kept(entry.key().as_str())).map(|entry| entry.syntax().text().to_string().trim().to_owned()).collect()
    };
    let new = lines(made, &|_| true);
    let old = source[span(&node)].to_owned();
    let brought = bring_resources(source.to_owned(), donor, &sections, new.iter().flat_map(|line| references(line)).collect(), scene, "")?;
    // The resources moved the node.
    let node = find_scene_node(&brought.text, path)?;
    let mut body = lines(&node, &|key| key == "unique_name_in_owner");
    body.extend(new.iter().map(|line| rename_references(line, &brought.ids)));
    body.extend(lines(&node, &|key| key.starts_with("metadata/")));
    let whole = span(&node);
    let end = whole.start + brought.text[whole.clone()].trim_end().len();
    let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
    let header = brought.text[whole.start..end].lines().next().unwrap_or_default();
    let kind = node.field("type").map(|value| span(&value)).ok_or("Ce nœud n’a pas de classe.")?;
    let header = format!("{}\"{class}\"{}", &header[..kind.start - whole.start], &header[kind.end - whole.start..]);
    let mut text = brought.text.clone();
    text.replace_range(whole.start..end, &std::iter::once(header).chain(body).collect::<Vec<_>>().join(newline));
    finish(Brought { text, ..brought }, donor, &old)
}

/// The text with some properties of the material that `donor` holds, written
/// in the material `id`, or in the `[resource]` of a file when it is empty.
fn mask(source: &str, scene: &str, id: &str, donor: &str, names: &[String], order: &[String]) -> Result<String, String> {
    let sections = donor_sections(donor);
    let made = sections.iter().find(|section| section.field_str("type").as_deref() == Some("ParticleProcessMaterial")).ok_or("Godot n’a pas pu lire ce masque.")?;
    let value = |section: &Section, name: &str| section.property(name).map(|value| value.syntax().text().to_string());
    let new: Vec<(&String, Option<String>)> = names.iter().map(|name| (name, value(made, name))).collect();
    let used = new.iter().filter_map(|(_, value)| value.as_ref()).flat_map(|value| references(value)).collect();
    let mut brought = bring_resources(source.to_owned(), donor, &sections, used, scene, id)?;
    let mut replaced = String::new();
    for (name, after) in new {
        let section = if id.is_empty() { main_resource(&brought.text)? } else { sub_resource(&brought.text, id)? };
        let before = value(&section, name);
        let after = after.map(|after| rename_references(&after, &brought.ids));
        replaced += before.as_deref().unwrap_or_default();
        if before != after {
            brought.text = write_property(&brought.text, &section, name, before.as_deref(), after.as_deref(), order)?;
        }
    }
    finish(brought, donor, &replaced)
}

impl super::Document {
    pub(crate) fn convert_particles(&self, scene: &str, path: &str, donor: &str) -> Result<SceneChange, String> {
        let selection = vec![path.to_owned()];
        let text = convert(&self.text, scene, path, donor)?;
        Ok(SceneChange { text, before: selection.clone(), after: selection, operation: SceneOperation::Particles, file: None })
    }

    /// `file` holds the material when the scene does not.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mask_particles(&self, scene: &str, file: &str, id: &str, donor: &str, names: &[String], order: &[String], selection: &[String]) -> Result<SceneChange, String> {
        let source = if file.is_empty() { self.text.clone() } else { self.file_source(file)? };
        let text = mask(&source, if file.is_empty() { scene } else { file }, id, donor, names, order)?;
        let mut change = if file.is_empty() {
            SceneChange { text, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::Particles, file: None }
        } else {
            self.file_change(file, text, selection)
        };
        change.operation = SceneOperation::Particles;
        Ok(change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://spark.png\" id=\"1_spark\"]\n\n[sub_resource type=\"Curve\" id=\"Curve_old\"]\n\n[node name=\"Level\" type=\"Node2D\" unique_id=1]\n\n[node name=\"Fire\" type=\"CPUParticles2D\" parent=\".\" unique_id=2 groups=[\"hot\"]]\nunique_name_in_owner = true\namount = 20\ntexture = ExtResource(\"1_spark\")\nscale_amount_curve = SubResource(\"Curve_old\")\nmetadata/kept = 1\n\n[node name=\"Under\" type=\"Node2D\" parent=\"Fire\" unique_id=3]\n";
    const GPU: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://spark.png\" id=\"1_abc\"]\n\n[sub_resource type=\"CurveTexture\" id=\"CurveTexture_x\"]\n\n[sub_resource type=\"ParticleProcessMaterial\" id=\"ParticleProcessMaterial_x\"]\nscale_curve = SubResource(\"CurveTexture_x\")\n\n[node name=\"Fire\" type=\"GPUParticles2D\"]\namount = 20\ntexture = ExtResource(\"1_abc\")\nprocess_material = SubResource(\"ParticleProcessMaterial_x\")\n";

    #[test]
    fn a_node_changes_class_and_keeps_its_place() {
        let text = convert(SCENE, "res://level.tscn", "Fire", GPU).unwrap();
        assert_eq!(
            text,
            "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://spark.png\" id=\"1_spark\"]\n\n[sub_resource type=\"CurveTexture\" id=\"CurveTexture_x\"]\n\n[sub_resource type=\"ParticleProcessMaterial\" id=\"ParticleProcessMaterial_x\"]\nscale_curve = SubResource(\"CurveTexture_x\")\n\n[node name=\"Level\" type=\"Node2D\" unique_id=1]\n\n[node name=\"Fire\" type=\"GPUParticles2D\" parent=\".\" unique_id=2 groups=[\"hot\"]]\nunique_name_in_owner = true\namount = 20\ntexture = ExtResource(\"1_spark\")\nprocess_material = SubResource(\"ParticleProcessMaterial_x\")\nmetadata/kept = 1\n\n[node name=\"Under\" type=\"Node2D\" parent=\"Fire\" unique_id=3]\n"
        );
        assert!(convert(&SCENE.replace("amount = 20", "amount = 20\nscript = ExtResource(\"1_spark\")"), "res://level.tscn", "Fire", GPU).is_err());
    }

    #[test]
    fn a_mask_replaces_the_former_one() {
        let donor = |id: &str| format!("[gd_scene format=4]\n\n[sub_resource type=\"Image\" id=\"Image_{id}\"]\ndata = {{}}\n\n[sub_resource type=\"ImageTexture\" id=\"ImageTexture_{id}\"]\nimage = SubResource(\"Image_{id}\")\n\n[sub_resource type=\"ParticleProcessMaterial\" id=\"ParticleProcessMaterial_x\"]\nemission_shape = 4\nemission_point_texture = SubResource(\"ImageTexture_{id}\")\n\n[node name=\"A\" type=\"GPUParticles2D\"]\nprocess_material = SubResource(\"ParticleProcessMaterial_x\")\n");
        let names = ["emission_shape", "emission_point_texture"].map(str::to_owned);
        let order = ["emission_shape", "emission_point_texture", "gravity"].map(str::to_owned);
        let file = "[gd_resource type=\"ParticleProcessMaterial\" format=3]\n\n[resource]\ngravity = Vector3(0, 98, 0)\n";
        let first = mask(file, "res://fire.tres", "", &donor("a"), &names, &order).unwrap();
        assert!(first.starts_with("[gd_resource type=\"ParticleProcessMaterial\" format=4]\n\n[sub_resource type=\"Image\" id=\"Image_a\"]"), "{first}");
        assert!(first.ends_with("[resource]\nemission_shape = 4\nemission_point_texture = SubResource(\"ImageTexture_a\")\ngravity = Vector3(0, 98, 0)\n"), "{first}");
        let second = mask(&first, "res://fire.tres", "", &donor("b"), &names, &order).unwrap();
        assert_eq!(second, first.replace("_a\"", "_b\""));
        // In a scene, the textures come before the material that uses them.
        let scene = "[gd_scene format=3]\n\n[sub_resource type=\"ParticleProcessMaterial\" id=\"M\"]\n\n[node name=\"A\" type=\"GPUParticles2D\"]\nprocess_material = SubResource(\"M\")\n";
        let text = mask(scene, "res://a.tscn", "M", &donor("a"), &names, &order).unwrap();
        assert!(text.contains("[sub_resource type=\"ParticleProcessMaterial\" id=\"M\"]\nemission_shape = 4\nemission_point_texture = SubResource(\"ImageTexture_a\")\n\n[node"), "{text}");
        assert!(text.find("id=\"ImageTexture_a\"") < text.find("id=\"M\""));
    }
}
