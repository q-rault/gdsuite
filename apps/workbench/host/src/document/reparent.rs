use super::names::free_name;
use super::duplicate::{
    copy_block, is_instance, join_path, remap_scene_path, replace_string_field, resolve_scene_path,
    split_path, visit_paths,
};
use super::{
    SceneChange, SceneOperation, Storage, is_local_section, promote_transform,
    replace_node_transform, replace_vector_transform, scene_node_path, span, transform_items,
};
use crate::transform::{Component, Pose};
use gdsyntax::resource::{self, Section};
use serde::Deserialize;
use std::{collections::HashMap, ops::Range};

const UNSAFE: &str = "Le changement de parent ne peut pas être enregistré avec certitude.";
const AMBIGUOUS: &str =
    "Un chemin de nœud ou une piste d’animation ne peut pas être mis à jour avec certitude.";

#[derive(Deserialize)]
pub struct TrackUse {
    resource: Option<String>,
    root: Option<String>,
    index: usize,
    path: String,
}

pub(super) fn plan(
    text: &str,
    source: &str,
    parent: &str,
    live_paths: &[String],
    before: Pose,
    after: Pose,
    tracks: &[TrackUse],
) -> Result<Option<SceneChange>, String> {
    if source == "." {
        return Err("La racine de la scène ne peut pas être déplacée.".into());
    }
    if within(parent, source) {
        return Err(
            "Un nœud ne peut pas être déposé sur lui-même ou sur un de ses enfants.".into(),
        );
    }
    let parsed = resource::parse(text);
    if parsed.has_errors() {
        return Err(UNSAFE.into());
    }
    let sections = parsed.file().sections().collect::<Vec<_>>();
    let mut nodes = HashMap::new();
    for section in &sections {
        if let Some(path) = scene_node_path(section)
            && nodes.insert(path, section).is_some()
        {
            return Err(UNSAFE.into());
        }
    }
    let source_node = nodes
        .get(source)
        .filter(|section| is_local_section(section) || is_instance(section))
        .ok_or("Le nœud est hérité ou provient d’une scène instanciée.")?;
    if !nodes
        .get(parent)
        .is_some_and(|node| is_local_section(node) || is_instance(node))
    {
        return Err("Le nouveau parent est hérité ou en lecture seule.".into());
    }
    let (old_parent, name) = split_path(source);
    if parent == old_parent {
        return Ok(None);
    }
    if source_node.field("index").is_some() {
        return Err("La scène fixe explicitement l’ordre de ce nœud sous son parent.".into());
    }
    let new_name = free_name(name, |name| {
        let path = join_path(parent, name);
        nodes.contains_key(&path) || live_paths.contains(&path)
    });
    let destination = join_path(parent, &new_name);
    let mapping = HashMap::from([(source, destination.clone())]);
    let mapped = |path: &str| remap_scene_path(path, &mapping).unwrap_or_else(|| path.into());
    let rewrite = |origin: Option<&str>, path: &str| -> Result<String, String> {
        let names = path.split(':').next().unwrap_or_default();
        if names.is_empty() {
            return Ok(path.into());
        }
        let mentions_source = names
            .split('/')
            .any(|part| part.trim_start_matches('%') == name);
        if let Some(origin) = origin
            && let Some(target) = resolve_scene_path(origin, path)
        {
            let new_origin = mapped(origin);
            let new_target = mapped(&target);
            // Godot walks each segment. A path like A/../B can break when A
            // moves even though its normalized destination is the same.
            if (mentions_source || origin != new_origin || target != new_target)
                && names
                    .split('/')
                    .skip_while(|part| matches!(*part, ".." | "." | ""))
                    .any(|part| part == "..")
            {
                return Err(AMBIGUOUS.into());
            }
            if resolve_scene_path(&new_origin, path).as_ref() == Some(&new_target) {
                return Ok(path.into());
            }
            return Ok(relative_path(
                &new_origin,
                &new_target,
                &path[names.len()..],
            ));
        }
        if mentions_source || origin.is_some_and(|origin| within(origin, source)) {
            return Err(AMBIGUOUS.into());
        }
        Ok(path.into())
    };

    let mut track_changes = HashMap::new();
    let mut rewritten_tracks = HashMap::new();
    for track in tracks {
        let updated = rewrite(track.root.as_deref(), &track.path)?;
        let Some(resource) = &track.resource else {
            if updated != track.path {
                return Err("Une piste d’une animation externe doit être modifiée.".into());
            }
            continue;
        };
        let key = (resource.clone(), track.index);
        let change = (track.path.as_str(), updated);
        if let Some(previous) = track_changes.insert(key.clone(), change.clone())
            && previous != change
        {
            return Err("Une animation partagée nécessite des chemins différents.".into());
        }
        if change.0 != change.1 {
            rewritten_tracks.insert(key, change);
        }
    }

    let mut edits = Vec::new();
    let mut blocks = Vec::new();
    let mut insertion = None;
    for section in &sections {
        let origin = scene_node_path(section);
        let moving = origin.as_deref().is_some_and(|path| within(path, source));
        let section_kind = section.name();
        let fields: &[&str] = match section_kind.as_deref() {
            Some("node") => &["parent", "owner"],
            Some("connection") => &["from", "to"],
            Some("editable") => &["path"],
            _ => &[],
        };
        let mut section_edits = Vec::new();
        if origin.as_deref() == Some(source) && new_name != name {
            replace_string_field(section, "name", &new_name, &mut section_edits);
        }
        for field in fields {
            if let Some(value) = section.field_str(field) {
                let updated = if *field == "parent" && origin.as_deref() == Some(source) {
                    parent.to_owned()
                } else {
                    mapped(&value)
                };
                if *field == "owner"
                    && moving
                    && !origin.as_deref().is_some_and(|path| {
                        let path = mapped(path);
                        path != updated && within(&path, &updated)
                    })
                {
                    return Err("Le nœud perdrait son propriétaire après le déplacement.".into());
                }
                if value != updated {
                    replace_string_field(section, field, &updated, &mut section_edits);
                }
            }
        }
        let animation = section_kind.as_deref() == Some("sub_resource")
            && section.field_str("type").as_deref() == Some("Animation");
        let resource_id = section.field_str("id");
        for property in section.properties() {
            let Some(value) = property.value() else {
                continue;
            };
            let key = property.key();
            let track = key
                .strip_prefix("tracks/")
                .and_then(|key| key.strip_suffix("/path"))
                .and_then(|index| index.parse::<usize>().ok());
            let mut error = None;
            visit_paths(&value, &mut |path, argument| {
                let result = if let (true, Some(id), Some(index), true) = (
                    animation,
                    resource_id.as_deref(),
                    track,
                    value.node_path().is_some(),
                ) {
                    if let Some((before, after)) = track_changes.get(&(id.to_owned(), index)) {
                        if *before != path {
                            Err(AMBIGUOUS.into())
                        } else {
                            rewritten_tracks.remove(&(id.to_owned(), index));
                            Ok(after.clone())
                        }
                    } else {
                        rewrite(None, &path)
                    }
                } else {
                    rewrite(origin.as_deref(), &path)
                };
                match result {
                    Ok(updated) if updated != path => {
                        section_edits
                            .push((span(argument), serde_json::json!(updated).to_string()));
                    }
                    Err(message) => error = Some(message),
                    _ => {}
                }
            });
            if let Some(error) = error {
                return Err(error);
            }
        }
        if moving {
            if section.field("instance_placeholder").is_some()
                || section
                    .property("unique_name_in_owner")
                    .is_some_and(|value| value.as_bool() != Some(false))
            {
                return Err(UNSAFE.into());
            }
            let range = block_range(text, section)?;
            let mut block = copy_block(text, range.clone(), section_edits);
            // Keep the original line endings and blank lines with each moved section.
            let trailing = text[range.clone()].trim_end_matches(['\r', '\n']).len();
            block.push_str(&text[range.start + trailing..range.end]);
            if origin.as_deref() == Some(source) {
                block = write_pose(block, before, after, is_instance(source_node))?;
            }
            blocks.push(block);
            edits.push((range, String::new()));
        } else {
            edits.extend(section_edits);
            if origin.as_deref().is_some_and(|path| within(path, parent)) {
                insertion = Some(block_range(text, section)?.end);
            }
        }
    }
    if !rewritten_tracks.is_empty() {
        return Err(AMBIGUOUS.into());
    }
    let insertion = insertion.ok_or(UNSAFE)?;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut moved = String::new();
    if !text[..insertion].ends_with('\n') {
        moved.push_str(newline);
    }
    for block in blocks {
        moved.push_str(&block);
        if !block.ends_with('\n') {
            moved.push_str(newline);
        }
    }
    edits.push((insertion..insertion, moved));
    edits.sort_unstable_by_key(|(range, _)| (range.start, range.end));
    let mut output = text.to_owned();
    let mut end = text.len();
    for (range, value) in edits.into_iter().rev() {
        if range.end > end {
            return Err(UNSAFE.into());
        }
        end = range.start;
        output.replace_range(range, &value);
    }
    if resource::parse(&output).has_errors() {
        return Err(UNSAFE.into());
    }
    Ok(Some(SceneChange {
        text: output,
        before: vec![source.into()],
        after: vec![destination],
        operation: SceneOperation::Reparent,
        file: None,
    }))
}

fn within(path: &str, ancestor: &str) -> bool {
    ancestor == "."
        || path == ancestor
        || path
            .strip_prefix(ancestor)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

pub(super) fn relative_path(origin: &str, target: &str, suffix: &str) -> String {
    let source = origin
        .split('/')
        .filter(|part| *part != ".")
        .collect::<Vec<_>>();
    let dest = target
        .split('/')
        .filter(|part| *part != ".")
        .collect::<Vec<_>>();
    let common = source.iter().zip(&dest).take_while(|(a, b)| a == b).count();
    let path = std::iter::repeat_n("..", source.len() - common)
        .chain(dest[common..].iter().copied())
        .collect::<Vec<_>>()
        .join("/");
    format!("{}{suffix}", if path.is_empty() { "." } else { &path })
}

fn block_range(text: &str, section: &Section) -> Result<Range<usize>, String> {
    let header = section.header().ok_or(UNSAFE)?;
    let header_start = span(&header).start;
    let start = text[..header_start]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    if !text[start..header_start].trim().is_empty() {
        return Err(UNSAFE.into());
    }
    let last = section
        .properties()
        .last()
        .map_or_else(|| span(&header).end, |p| span(&p).end);
    let mut lines = text[last..].split_inclusive('\n');
    let tail = lines.next().unwrap_or_default();
    if !tail.trim().is_empty() && !tail.trim_start().starts_with(['#', ';']) {
        return Err(UNSAFE.into());
    }
    let mut end = last + tail.len();
    for line in lines.take_while(|line| line.trim().is_empty()) {
        end += line.len();
    }
    Ok(start..end)
}

fn write_pose(
    mut block: String,
    before: Pose,
    after: Pose,
    instance: bool,
) -> Result<String, String> {
    let basis_changed = before.basis != after.basis;
    let pose_changed = basis_changed || before.position != after.position;
    // Reparse after each edit so the transform writer always sees current spans.
    for component in Component::ALL {
        let parsed = resource::parse(&block);
        let node = parsed.file().sections().next().ok_or(UNSAFE)?;
        match transform_items(&node, component)? {
            Storage::Matrix(_) if component != Component::Scale => {
                replace_node_transform(&mut block, &node, component, before, after)?;
            }
            Storage::Matrix(_) => {}
            Storage::Vector(_, _)
                if (basis_changed && (after.rotation.is_none() || after.scale.is_none()))
                    || (instance
                        && pose_changed
                        && ["position", "rotation", "rotation_degrees", "scale"]
                            .iter()
                            .all(|property| node.property(property).is_none())) =>
            {
                promote_transform(&mut block, &node, after)?;
                break;
            }
            Storage::Vector(property, items)
                if component == Component::Position || basis_changed =>
            {
                replace_vector_transform(
                    &mut block, &node, component, property, items, before, after,
                )?;
            }
            Storage::Vector(_, _) => {}
        }
    }
    Ok(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMPLE: &str = r#"[gd_scene format=3]

[node name="World" type="Node3D"]

[node name="A" type="Node3D" parent="." unique_id=12]
position = Vector3(5, 0, 0)

[node name="B" type="Node3D" parent="."]

[node name="Child" type="Node3D" parent="B"]

[node name="C" type="Node3D" parent="."]
"#;

    fn pose(x: f64) -> Pose {
        Pose {
            basis: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
            position: [x, 0., 0.],
            rotation: Some([0.; 3]),
            rotation_degrees: Some([0.; 3]),
            scale: Some([1.; 3]),
        }
    }

    fn move_a(text: &str, tracks: &[TrackUse]) -> Result<SceneChange, String> {
        plan(text, "A", "B", &[], pose(5.), pose(3.), tracks).map(Option::unwrap)
    }

    #[test]
    fn moves_a_section_after_the_last_descendant_and_keeps_vector_storage() {
        let change = move_a(SIMPLE, &[]).unwrap();
        let start = SIMPLE.find("[node name=\"A\"").unwrap();
        let end = SIMPLE.find("[node name=\"B\"").unwrap();
        let insertion = SIMPLE.find("[node name=\"C\"").unwrap();
        let block = SIMPLE[start..end]
            .replace("parent=\".\"", "parent=\"B\"")
            .replace("Vector3(5,", "Vector3(3,");
        assert_eq!(
            change.text,
            format!(
                "{}{}{block}{}",
                &SIMPLE[..start],
                &SIMPLE[end..insertion],
                &SIMPLE[insertion..]
            )
        );
        assert_eq!(change.before, ["A"]);
        assert_eq!(change.after, ["B/A"]);
        let root = plan(&change.text, "B/A", ".", &[], pose(3.), pose(5.), &[])
            .unwrap()
            .unwrap();
        assert_eq!(root.after, ["A"]);
        assert!(root.text.ends_with(&SIMPLE[start..end]));
    }

    #[test]
    fn moves_descendants_and_rewrites_node_paths_connections_and_editable_paths() {
        let scene = SIMPLE
            .replace("[node name=\"World\"", "[ext_resource type=\"PackedScene\" path=\"res://instance.tscn\" id=\"1\"]\n\n[node name=\"World\"")
            .replace("[node name=\"A\"", "metadata/from_root = NodePath(\"A/Instance/Leaf:position\")\n\n[node name=\"A\"")
            .replace("[node name=\"B\"", concat!(
                "[node name=\"Instance\" parent=\"A\" instance=ExtResource(\"1\")]\n\n",
                "[node name=\"Leaf\" parent=\"A/Instance\" index=\"0\"]\n",
                "metadata/refs = {\"out\": [NodePath(\"../../../C\")], \"within\": NodePath(\"../..\")}\n\n",
                "[node name=\"B\""
            ))
            + r#"
[connection signal="tree_entered" from="A/Instance/Leaf" to="B" method="show"]

[editable path="A/Instance"]
"#;
        assert!(
            !resource::parse(&scene).has_errors(),
            "{:?}",
            resource::parse(&scene).errors()
        );
        let change = move_a(&scene, &[]).unwrap();
        for expected in [
            r#"NodePath("B/A/Instance/Leaf:position")"#,
            r#"name="Instance" parent="B/A""#,
            r#"name="Leaf" parent="B/A/Instance""#,
            r#"{"out": [NodePath("../../../../C")], "within": NodePath("../..")}"#,
            r#"from="B/A/Instance/Leaf" to="B""#,
            r#"[editable path="B/A/Instance"]"#,
        ] {
            assert!(
                change.text.contains(expected),
                "{expected}\n{}",
                change.text
            );
        }
    }

    #[test]
    fn uses_animation_roots_and_refuses_incompatible_shared_tracks() {
        let scene = SIMPLE.replace(
            "[node name=\"World\"",
            "[sub_resource type=\"Animation\" id=\"walk\"]\ntracks/0/path = NodePath(\"../A:position:y\")\n\n[node name=\"World\"",
        );
        let track = |root: &str| TrackUse {
            resource: Some("walk".into()),
            root: Some(root.into()),
            index: 0,
            path: "../A:position:y".into(),
        };
        let change = move_a(&scene, &[track("C")]).unwrap();
        assert!(
            change
                .text
                .contains(r#"tracks/0/path = NodePath("../B/A:position:y")"#)
        );
        assert!(move_a(&scene, &[track("C"), track("B/Child")]).is_err());
        assert!(move_a(&scene, &[]).is_err());
        assert!(
            move_a(
                &scene,
                &[TrackUse {
                    resource: None,
                    ..track("C")
                }]
            )
            .is_err()
        );
    }

    #[test]
    fn moves_a_saved_instance_but_refuses_an_internal_override() {
        let scene = SIMPLE
            .replace("[node name=\"World\"", "[ext_resource type=\"PackedScene\" path=\"res://instance.tscn\" id=\"1\"]\n\n[node name=\"World\"")
            .replace(
                "[node name=\"A\" type=\"Node3D\" parent=\".\" unique_id=12]\nposition = Vector3(5, 0, 0)",
                "[node name=\"A\" parent=\".\" unique_id=12 instance=ExtResource(\"1\")]\n\n[node name=\"Internal\" parent=\"A\" index=\"0\"]",
            );
        assert!(plan(&scene, "A/Internal", "B", &[], pose(5.), pose(3.), &[]).is_err());
        let change = move_a(&scene, &[]).unwrap();
        assert!(change.text.contains(
            r#"parent="B" unique_id=12 instance=ExtResource("1")]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 3, 0, 0)"#
        ));
        assert!(
            change
                .text
                .contains(r#"[node name="Internal" parent="B/A" index="0"]"#)
        );
    }

    #[test]
    fn a_name_already_taken_there_is_numbered() {
        let scene = SIMPLE.replace("[node name=\"Child\"", "[node name=\"A\"") + "metadata/a = NodePath(\"../A\")\n";
        let change = move_a(&scene, &[]).unwrap();
        assert_eq!(change.after, ["B/A2"]);
        assert!(change.text.contains("[node name=\"A2\" type=\"Node3D\" parent=\"B\" unique_id=12]"), "{}", change.text);
        assert!(change.text.contains("metadata/a = NodePath(\"../B/A2\")"), "{}", change.text);
        let change = plan(SIMPLE, "A", "B", &["B/A".into()], pose(5.), pose(3.), &[]).unwrap().unwrap();
        assert_eq!(change.after, ["B/A2"], "a node that only Godot has counts too");
    }

    #[test]
    fn rejects_root_cycles_missing_nodes_and_unknown_transforms() {
        for (src, dst) in [
            (".", "B"),
            ("A", "A"),
            ("B", "B/Child"),
            ("A", "Missing"),
            ("Missing", "B"),
        ] {
            assert!(
                plan(SIMPLE, src, dst, &[], pose(5.), pose(3.), &[]).is_err(),
                "{src} -> {dst}"
            );
        }
        assert!(move_a(&SIMPLE.replace("position = ", "global_position = "), &[]).is_err());
        assert!(
            move_a(
                &SIMPLE.replace(
                    "Vector3(5, 0, 0)",
                    "Vector3(5, 0, 0)\nmetadata/absolute = NodePath(\"/root/World/C\")"
                ),
                &[]
            )
            .is_err()
        );
    }
}
