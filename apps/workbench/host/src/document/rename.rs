use super::names::free_name;
use super::duplicate::{
    is_instance, join_path, remap_scene_path, remap_value, replace_string_field, split_path,
    visit_paths,
};
use super::{SceneChange, SceneOperation, is_local_section, scene_node_path};
use gdsyntax::resource;
use std::collections::HashMap;

/// The name without its spaces, when Godot takes it for a node.
pub(crate) fn checked_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(|ch| ch.is_control() || ".:/@\"%".contains(ch)) {
        return Err("Nom de nœud invalide. Les caractères . : / @ \" % sont réservés.".into());
    }
    Ok(name)
}

pub(super) fn plan(
    text: &str,
    original: &str,
    name: &str,
    live_paths: &[String],
) -> Result<Option<SceneChange>, String> {
    let name = checked_name(name)?;
    if original == "." {
        return Err("La racine de la scène est en lecture seule pour cette action.".into());
    }
    let (parent, old_name) = split_path(original);
    if name == old_name {
        return Ok(None);
    }
    let parsed = resource::parse(text);
    let sections = parsed.file().sections().collect::<Vec<_>>();
    let mut matching = sections
        .iter()
        .filter(|section| scene_node_path(section).as_deref() == Some(original));
    let source = matching
        .next()
        .ok_or("Le nœud ne figure pas dans le fichier de scène.")?;
    if matching.next().is_some() || (!is_local_section(source) && !is_instance(source)) {
        return Err("Le nœud est hérité ou en lecture seule.".into());
    }
    let unique = |section: &resource::Section| {
        section
            .property("unique_name_in_owner")
            .is_some_and(|value| value.as_bool() == Some(true))
    };
    // As Godot does: the name asked must be free when it is unique in the scene, and then
    // a sibling that has it only gives it a number. This can lead back to its own name.
    let numbered = free_name(name, |name| {
        let path = join_path(parent, name);
        name != old_name
            && (live_paths.contains(&path) || sections.iter().any(|section| scene_node_path(section).as_ref() == Some(&path)))
    });
    if unique(source)
        && sections
            .iter()
            .filter(|section| unique(section) && scene_node_path(section).as_deref() != Some(original))
            .filter_map(|section| section.field_str("name"))
            .any(|taken| taken == name || taken == numbered)
    {
        return Err("Un autre nœud de la scène a déjà ce nom unique.".into());
    }
    let name = numbered.as_str();
    if name == old_name {
        return Ok(None);
    }
    let renamed = join_path(parent, name);

    let mapping = HashMap::from([(original, renamed.clone())]);
    // Without one root for an animation, its paths stay ambiguous.
    let tracks = super::tree::track_roots(&sections).unwrap_or_default();
    let mut edits = Vec::new();
    replace_string_field(source, "name", name, &mut edits);
    for section in &sections {
        let section_kind = section.name();
        let fields: &[&str] = match section_kind.as_deref() {
            Some("node") => &["parent", "owner"],
            Some("connection") => &["from", "to"],
            Some("editable") => &["path"],
            _ => &[],
        };
        for field in fields {
            if let Some(value) = section.field_str(field)
                && let Some(mapped) = remap_scene_path(&value, &mapping)
            {
                replace_string_field(section, field, &mapped, &mut edits);
            }
        }

        let origin = scene_node_path(section).or_else(|| tracks.get(&section.field_str("id")?).filter(|_| section_kind.as_deref() == Some("sub_resource")).cloned());
        let mapped_origin = origin
            .as_deref()
            .and_then(|path| remap_scene_path(path, &mapping));
        for property in section.properties() {
            let Some(value) = property.value() else {
                continue;
            };
            let mut ambiguous = false;
            visit_paths(&value, &mut |path, _| {
                let names = path.split(':').next().unwrap_or_default();
                if origin.is_none() || names.starts_with('/') || names.starts_with('%') {
                    ambiguous |= names
                        .split('/')
                        .any(|part| part.trim_start_matches('%') == old_name);
                }
            });
            if ambiguous {
                return Err("Une ressource contient un chemin de nœud dont le contexte de renommage est ambigu.".into());
            }
            if let Some(origin) = origin.as_deref() {
                remap_value(
                    &value,
                    origin,
                    mapped_origin.as_deref().unwrap_or(origin),
                    &mapping,
                    &mut edits,
                );
            }
        }
    }

    let mut output = text.to_owned();
    edits.sort_unstable_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (span, value) in edits {
        output.replace_range(span, &value);
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide avec ce nom.".into());
    }
    Ok(Some(SceneChange {
        text: output,
        before: vec![original.into()],
        after: vec![renamed],
        operation: SceneOperation::Rename,
        file: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = r#"[gd_scene format=3]
[node name="World" type="Node3D"]
metadata/from_root = NodePath("A/Child:position")
[node name="A" type="Node3D" parent="." unique_id=12]
[node name="Child" type="Node3D" parent="A"]
metadata/outside = NodePath("../../B")
[node name="B" type="Node3D" parent="."]
metadata/target = {"path": NodePath("../A/Child")}
[connection signal="tree_entered" from="A/Child" to="B" method="show"]
"#;

    #[test]
    fn updates_hierarchy_and_serialized_references_without_changing_node_identity() {
        let renamed = plan(SCENE, "A", "Bâtiment Nord", &[]).unwrap().unwrap();
        assert_eq!(renamed.after, ["Bâtiment Nord"]);
        assert!(
            renamed
                .text
                .contains(r#"name="Bâtiment Nord" type="Node3D" parent="." unique_id=12"#)
        );
        assert!(renamed.text.contains(r#"parent="Bâtiment Nord""#));
        assert!(
            renamed
                .text
                .contains(r#"NodePath("Bâtiment Nord/Child:position")"#)
        );
        assert!(
            renamed
                .text
                .contains(r#"NodePath("../Bâtiment Nord/Child")"#)
        );
        assert!(renamed.text.contains(r#"NodePath("../../B")"#));
        assert!(
            renamed
                .text
                .contains(r#"from="Bâtiment Nord/Child" to="B""#)
        );
    }

    #[test]
    fn a_name_already_taken_is_numbered() {
        let renamed = |from: &str, to: &str, live: &[&str]| {
            let live: Vec<String> = live.iter().map(|path| (*path).to_owned()).collect();
            plan(SCENE, from, to, &live).unwrap().map(|change| change.after[0].clone())
        };
        assert_eq!(renamed("A", "B", &[]).unwrap(), "B2");
        assert_eq!(renamed("A", "B", &["B2"]).unwrap(), "B3", "a node that only Godot has counts too");
        assert_eq!(renamed("A/Child", "B", &[]).unwrap(), "A/B", "another parent");
        // A2 renamed A, next to A: Godot finds A2 free, since it is its own name.
        let scene = SCENE.replace("name=\"B\"", "name=\"A2\"");
        assert!(plan(&scene, "A2", "A", &[]).unwrap().is_none());
    }

    #[test]
    fn a_unique_name_already_taken_is_refused() {
        let scene = SCENE.replace("parent=\"A\"]", "parent=\"A\"]\nunique_name_in_owner = true").replace("name=\"B\" type=\"Node3D\" parent=\".\"]", "name=\"B\" type=\"Node3D\" parent=\".\"]\nunique_name_in_owner = true");
        assert!(plan(&scene, "A/Child", "B", &[]).is_err());
        assert!(plan(&scene, "A/Child", "C", &[]).is_ok());
    }

    #[test]
    fn rejects_invalid_names_and_ambiguous_resource_paths() {
        assert!(plan(SCENE, "A", "A", &[]).unwrap().is_none());
        assert!(plan(SCENE, "A", "A/B", &[]).is_err());
        let scene = SCENE.replace(
            "[node name=\"World\"",
            "[sub_resource type=\"Animation\" id=\"A1\"]\ntracks/0/path = NodePath(\"A/Child:position\")\n[node name=\"World\"",
        );
        assert!(plan(&scene, "A", "Renamed", &[]).is_err());
    }
}
