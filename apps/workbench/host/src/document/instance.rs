//! Instancing a scene of the project under a node: one
//! `[ext_resource type="PackedScene"]` line, reused when the scene already
//! instances that file, and one `[node … instance=ExtResource(…)]` section.

use super::{SceneChange, SceneOperation, external::{first_use, place_external}, library::new_id, names::free_name, scene_node_path, serialize_number, span};
use crate::transform::Axes;
use gdsyntax::resource::{self, AstNode, Section};
use std::collections::HashSet;

/// What the host reads from the file to instance: its uid and its root node.
pub struct Instanced<'a> {
    /// `res://coin/coin.tscn`.
    pub resource: &'a str,
    /// The text of that scene file.
    pub text: &'a str,
}

impl Instanced<'_> {
    fn header(&self) -> Option<Section> {
        resource::parse(self.text).file().sections().next()
    }

    /// The uid Godot writes next to the path, when the file has one.
    fn uid(&self) -> Option<String> {
        self.header().filter(|section| section.name().as_deref() == Some("gd_scene"))?.field_str("uid")
    }

    pub fn inherited_scene(&self, root: &str, uid: &str, root_id: i64) -> String {
        let id = new_id(&[], "1", self.resource);
        let base_uid = self.uid().map(|uid| format!(" uid={}", serde_json::json!(uid))).unwrap_or_default();
        let base_path = serde_json::json!(self.resource);
        let root = serde_json::json!(root);
        format!(
            "[gd_scene format=3 uid=\"{uid}\"]\n\n[ext_resource type=\"PackedScene\"{base_uid} path={base_path} id=\"{id}\"]\n\n[node name={root} unique_id={root_id} instance=ExtResource(\"{id}\")]\n"
        )
    }

    /// The root node: its name names the instance, and its basis stays.
    fn root(&self) -> Result<(String, Option<[String; 9]>), String> {
        let parsed = resource::parse(self.text);
        if parsed.has_errors() {
            return Err("Le parseur ne reconnaît pas cette scène.".into());
        }
        let root = parsed
            .file()
            .sections()
            .find(|section| section.name().as_deref() == Some("node"))
            .filter(|section| section.field("parent").is_none())
            .ok_or("Cette scène n’a pas de nœud racine.")?;
        let name = root.field_str("name").ok_or("Le nœud racine de cette scène n’a pas de nom.")?;
        let basis = match root.property("transform") {
            None => None,
            Some(value) => {
                let text = value.syntax().text().to_string();
                let numbers: Vec<String> = text
                    .trim()
                    .strip_prefix("Transform3D(")
                    .and_then(|inner| inner.strip_suffix(')'))
                    .ok_or("La transformation de la racine de cette scène est illisible.")?
                    .split(',')
                    .map(|number| number.trim().to_owned())
                    .collect();
                if numbers.len() != 12 {
                    return Err("La transformation de la racine de cette scène est illisible.".into());
                }
                Some(std::array::from_fn(|index| numbers[index].clone()))
            }
        };
        Ok((name, basis))
    }
}

#[derive(Clone, Copy)]
pub enum InstancePlacement<'a> {
    Viewport(Axes),
    Tree { parent: &'a str, name: &'a str },
}

pub(super) fn plan(
    text: &str,
    scene: &str,
    instanced: &Instanced,
    placement: InstancePlacement,
    previous: &[String],
    live_paths: &[String],
) -> Result<SceneChange, String> {
    if instanced.resource == scene {
        return Err("Une scène ne peut pas s’instancier elle-même.".into());
    }
    if instanced.resource.contains(['"', '\\', '\n']) || !instanced.resource.starts_with("res://") {
        return Err("Ce chemin de scène n’est pas valide.".into());
    }
    let parent = match placement {
        InstancePlacement::Viewport(_) => ".",
        InstancePlacement::Tree { parent, .. } => parent,
    };
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let mut nodes = sections.iter().filter_map(|section| scene_node_path(section).map(|path| (section, path)));
    let (root, root_path) = nodes.next().ok_or("La scène n’a pas de nœud racine.")?;
    if root_path != "." {
        return Err("La scène n’a pas de nœud racine valide.".into());
    }
    let mut taken: HashSet<String> = live_paths.iter().cloned().collect();
    let mut ids = HashSet::new();
    let mut node_end = None;
    let child_prefix = format!("{parent}/");
    for (node, path) in std::iter::once((root, root_path)).chain(nodes) {
        if parent == "." || path == parent || path.starts_with(&child_prefix) {
            node_end = Some(span(node).end);
        }
        taken.insert(path);
        if let Some(id) = node.field("unique_id").and_then(|value| value.as_int()) {
            ids.insert(id);
        }
    }
    let unique = (1..=i32::MAX).find(|id| !ids.contains(&i64::from(*id))).ok_or("Aucun identifiant de nœud disponible.")?;
    if !taken.contains(parent) {
        return Err("Le parent choisi est introuvable.".into());
    }
    let node_end = node_end.ok_or("Le parent choisi manque dans le fichier de la scène.")?;
    let (name, transform) = match placement {
        InstancePlacement::Viewport(position) => {
            let (base, basis) = instanced.root()?;
            let [x, y, z] = position.map(serialize_number).map(|number| number.ok_or("Placement hors limites."));
            let basis = basis.map(|numbers| numbers.join(", ")).unwrap_or_else(|| "1, 0, 0, 0, 1, 0, 0, 0, 1".into());
            (free_name(&base, |name| taken.contains(name)), Some(format!("transform = Transform3D({basis}, {}, {}, {})", x?, y?, z?)))
        }
        InstancePlacement::Tree { name, .. } => (name.to_owned(), None),
    };
    let path = if parent == "." { name.clone() } else { format!("{parent}/{name}") };
    if name.is_empty() || taken.contains(&path) {
        return Err("Le nom prévu par Godot est indisponible.".into());
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };

    // Reuse the line of a scene already instanced here.
    let externals: Vec<&Section> = sections.iter().filter(|section| section.name().as_deref() == Some("ext_resource")).collect();
    let existing = externals.iter().find(|section| {
        section.field_str("type").as_deref() == Some("PackedScene") && section.field_str("path").as_deref() == Some(instanced.resource)
    });
    let (id, external) = match existing.and_then(|section| section.field_str("id")) {
        Some(id) => (id, None),
        None => {
            let id = new_id(&sections, &(externals.len() + 1).to_string(), instanced.resource);
            let uid = instanced.uid().map(|uid| format!(" uid=\"{uid}\"")).unwrap_or_default();
            let line = format!("[ext_resource type=\"PackedScene\"{uid} path=\"{}\" id=\"{id}\"]{newline}", instanced.resource);
            // After the other external resources, or before the first section that could use it.
            let at = match externals.last() {
                Some(last) => {
                    let header = span(&last.header().ok_or("En-tête de ressource introuvable.")?).end;
                    text[header..].find('\n').map_or(text.len(), |offset| header + offset + 1)
                }
                None => {
                    let first = sections
                        .iter()
                        .find(|section| matches!(section.name().as_deref(), Some("sub_resource" | "node")))
                        .ok_or("La scène n’a pas de nœud.")?;
                    span(first).start
                }
            };
            let line = if externals.is_empty() { format!("{line}{newline}") } else { line };
            (id, Some((at, line)))
        }
    };

    let mut node = format!(
        "{newline}{newline}[node name={} parent={} unique_id={unique} instance=ExtResource(\"{id}\")]",
        serde_json::json!(name), serde_json::json!(parent)
    );
    if let Some(transform) = transform {
        node.push_str(newline);
        node.push_str(&transform);
    }
    let mut output = text.to_owned();
    // A section ends before its last newline: the file keeps its own ending.
    output.insert_str(node_end, &node);
    let new_external = external.is_some();
    if let Some((at, line)) = external {
        output.insert_str(at, &line);
    }
    if matches!(placement, InstancePlacement::Tree { .. }) {
        let reference = format!("ExtResource(\"{id}\")");
        let earlier_use = first_use(text, &sections, &reference, 0).is_some_and(|key| key[0] <= node_end);
        if new_external || !earlier_use {
            output = place_external(output, &id)?;
        }
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide avec cette instance.".into());
    }
    Ok(SceneChange { text: output, before: previous.to_vec(), after: vec![path], operation: SceneOperation::Create, file: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    const COIN: &str = "[gd_scene format=3 uid=\"uid://coin\"]\n\n[node name=\"Coin\" type=\"Area3D\" unique_id=4]\ninput_ray_pickable = false\n";

    #[test]
    fn instances_a_scene_with_its_uid_and_reuses_its_line() {
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://stage.gd\" id=\"1_abcde\"]\n\n[node name=\"Stage\" type=\"Node3D\" unique_id=1]\nscript = ExtResource(\"1_abcde\")\n\n[node name=\"Coin\" type=\"Node3D\" parent=\".\" unique_id=2]\n";
        let coin = Instanced { resource: "res://coin/coin.tscn", text: COIN };
        let first = plan(scene, "res://stage.tscn", &coin, InstancePlacement::Viewport([1., 0.5, -2.]), &[], &["Coin".into()]).unwrap();
        assert_eq!(first.after, ["Coin2"]);
        let id = first.text.split("path=\"res://coin/coin.tscn\" id=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
        assert!(id.starts_with("2_"), "{id}");
        assert!(
            first.text.contains(&format!("id=\"1_abcde\"]\n[ext_resource type=\"PackedScene\" uid=\"uid://coin\" path=\"res://coin/coin.tscn\" id=\"{id}\"]\n\n[node name=\"Stage\"")),
            "{}",
            first.text
        );
        assert!(
            first.text.ends_with(&format!(
                "[node name=\"Coin2\" parent=\".\" unique_id=3 instance=ExtResource(\"{id}\")]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0.5, -2)\n"
            )),
            "{}",
            first.text
        );
        // A second coin reuses the same external resource.
        let second = plan(&first.text, "res://stage.tscn", &coin, InstancePlacement::Viewport([0., 0., 0.]), &[], &["Coin".into(), "Coin2".into()]).unwrap();
        assert_eq!(second.text.matches("[ext_resource type=\"PackedScene\"").count(), 1);
        assert!(second.text.contains(&format!("[node name=\"Coin3\" parent=\".\" unique_id=4 instance=ExtResource(\"{id}\")]")));
    }

    #[test]
    fn tree_drop_follows_the_parent_subtree_and_orders_the_external_by_first_use() {
        let scene = concat!(
            "[gd_scene format=3]\n\n",
            "[ext_resource type=\"Script\" path=\"res://sibling.gd\" id=\"1_script\"]\n\n",
            "[node name=\"Stage\" type=\"Node3D\"]\n\n",
            "[node name=\"Parent\" type=\"Node3D\" parent=\".\"]\n\n",
            "[node name=\"Coin\" type=\"Node3D\" parent=\"Parent\"]\n\n",
            "[node name=\"Leaf\" type=\"Node3D\" parent=\"Parent/Coin\"]\n\n",
            "[node name=\"Sibling\" type=\"Node3D\" parent=\".\"]\n",
            "script = ExtResource(\"1_script\")\n",
        );
        let coin = Instanced { resource: "res://coin/coin.tscn", text: COIN };
        let placement = InstancePlacement::Tree { parent: "Parent", name: "Coin2" };
        let tree = plan(scene, "res://stage.tscn", &coin, placement, &["Sibling".into()], &[]).unwrap();
        assert_eq!(tree.before, ["Sibling"]);
        assert_eq!(tree.after, ["Parent/Coin2"]);
        let id = tree.text.lines().nth(2).unwrap().split(" id=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(tree.text.lines().nth(2).unwrap().contains("res://coin/coin.tscn"));
        assert!(tree.text.contains(&format!(
            "parent=\"Parent/Coin\"]\n\n[node name=\"Coin2\" parent=\"Parent\" unique_id=1 instance=ExtResource(\"{id}\")]\n\n[node name=\"Sibling\""
        )), "{}", tree.text);
        let viewport = plan(scene, "res://stage.tscn", &coin, InstancePlacement::Viewport([0.; 3]), &[], &[]).unwrap();
        let tree = plan(&viewport.text, "res://stage.tscn", &coin, placement, &[], &[]).unwrap();
        assert_eq!(tree.text.matches("res://coin/coin.tscn").count(), 1);
        assert!(tree.text.lines().nth(2).unwrap().contains("res://coin/coin.tscn"));
    }

    #[test]
    fn keeps_the_root_basis_and_refuses_itself() {
        let scene = "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\" unique_id=1]\n";
        let tilted = "[gd_scene format=3]\n\n[node name=\"Ramp\" type=\"Node3D\"]\ntransform = Transform3D(2, 0, 0, 0, 1, 0, 0, 0, 1, 5, 5, 5)\n";
        let ramp = Instanced { resource: "res://ramp.tscn", text: tilted };
        let change = plan(scene, "res://stage.tscn", &ramp, InstancePlacement::Viewport([1., 2., 3.]), &[], &[]).unwrap();
        assert!(change.text.contains("[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://ramp.tscn\" id=\"1_"), "{}", change.text);
        assert!(change.text.contains("transform = Transform3D(2, 0, 0, 0, 1, 0, 0, 0, 1, 1, 2, 3)\n"), "{}", change.text);
        let own = Instanced { resource: "res://stage.tscn", text: scene };
        assert!(plan(scene, "res://stage.tscn", &own, InstancePlacement::Viewport([0.; 3]), &[], &[]).is_err());
    }
}
