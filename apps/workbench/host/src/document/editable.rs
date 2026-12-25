//! Editable children of an instance, as Godot saves them: `[editable path="Coin"]`
//! at the end of the scene. The children's changes go in override sections,
//! see `overrides`.

use super::overrides::{extent, is_override};
use super::{duplicate, scene_node_path, span};
use gdsyntax::resource::{self, Section};

/// The instances of the scene whose children are editable, in file order.
pub(super) fn roots(text: &str) -> Vec<String> {
    resource::parse(text)
        .file()
        .sections()
        .filter(|section| section.name().as_deref() == Some("editable"))
        .filter_map(|section| section.field_str("path"))
        .collect()
}

/// The section of a local instance of this scene, if `path` names one.
fn instance_section(text: &str, path: &str) -> Option<Section> {
    resource::parse(text)
        .file()
        .sections()
        .find(|section| scene_node_path(section).as_deref() == Some(path))
        .filter(duplicate::is_instance)
}

/// Whether a node is the root of an instance this scene stores.
pub(super) fn is_instance_root(text: &str, path: &str) -> bool {
    path != "." && instance_section(text, path).is_some()
}

/// Makes the children of an instance editable, or not. Turning it off drops
/// the overrides of its children, as Godot does when it saves the scene.
pub(super) fn toggle(text: &str, path: &str, on: bool) -> Result<String, String> {
    if !is_instance_root(text, path) {
        return Err("Seule une instance de la scène a des enfants modifiables.".into());
    }
    let listed = roots(text).iter().any(|root| root == path);
    if listed == on {
        return Ok(text.to_owned());
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let mut output = text.to_owned();
    if on {
        // Godot writes them last, after the connections, in the order of the nodes.
        let rank = |root: &str| sections.iter().position(|section| scene_node_path(section).as_deref() == Some(root));
        let mine = rank(path);
        let later = sections.iter().find(|section| {
            section.name().as_deref() == Some("editable") && section.field_str("path").is_some_and(|other| rank(&other) > mine)
        });
        let block = format!("[editable path=\"{path}\"]{newline}");
        match later {
            Some(section) => output.insert_str(span(section).start, &format!("{block}{newline}")),
            None => {
                let trimmed = output.trim_end_matches(['\r', '\n']).len();
                output.truncate(trimmed);
                output.push_str(&format!("{newline}{newline}{block}"));
            }
        }
    } else {
        let prefix = format!("{path}/");
        let mut ranges: Vec<_> = sections
            .iter()
            .filter(|section| match section.name().as_deref() {
                Some("editable") => section.field_str("path").as_deref() == Some(path),
                Some("node") => is_override(section) && scene_node_path(section).is_some_and(|other| other.starts_with(&prefix)),
                _ => false,
            })
            .map(|section| extent(text, section))
            .collect();
        ranges.sort_by_key(|range| std::cmp::Reverse(range.start));
        for range in ranges {
            output.replace_range(range, "");
        }
        let trimmed = output.trim_end_matches(['\r', '\n']).len();
        output.truncate(trimmed);
        output.push_str(newline);
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide.".into());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://coin\" path=\"res://coin.tscn\" id=\"1_c\"]\n\n[node name=\"Level\" type=\"Node3D\" unique_id=1]\n\n[node name=\"Coin\" parent=\".\" unique_id=10 instance=ExtResource(\"1_c\")]\n\n[node name=\"Lamp\" type=\"OmniLight3D\" parent=\".\" unique_id=2]\n\n[connection signal=\"ready\" from=\".\" to=\".\" method=\"go\"]\n";

    #[test]
    fn toggles_editable_children_after_the_connections() {
        let on = toggle(LEVEL, "Coin", true).unwrap();
        assert_eq!(on, format!("{LEVEL}\n[editable path=\"Coin\"]\n"));
        assert_eq!(roots(&on), ["Coin"]);
        assert!(toggle(LEVEL, "Lamp", true).is_err(), "only instances");
        assert_eq!(toggle(&on, "Coin", false).unwrap(), LEVEL);
    }
}
