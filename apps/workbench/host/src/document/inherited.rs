//! Inherited scenes: a root provided by a PackedScene, and local nodes added
//! under its nodes. Override sections are written by `overrides`.

use super::{scene_node_path, span};
use gdsyntax::resource::{self, Section};
use std::collections::HashMap;

pub(super) fn root_is_inherited(root: &Section) -> bool {
    root.field("parent").is_none()
        && root.field("type").is_none()
        && root.field("instance").is_some()
}

pub(crate) fn parent_field(id: Option<i64>) -> String {
    id.map(|id| format!(" parent_id_path=PackedInt32Array({id})"))
        .unwrap_or_default()
}

/// The next saved node in tree order, or the end of the last node section.
pub(super) fn insert_node(
    source: &mut String,
    path: &str,
    block: &str,
    live: &[String],
) -> Result<(), String> {
    let sections = resource::parse(source.as_str())
        .file()
        .sections()
        .collect::<Vec<_>>();
    let order: HashMap<_, _> = live
        .iter()
        .enumerate()
        .map(|(index, path)| (path.as_str(), index))
        .collect();
    let rank = order.get(path).ok_or("Nœud absent de l’arbre Godot.")?;
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut previous = None;
    for section in sections {
        let Some(node) = scene_node_path(&section) else {
            continue;
        };
        if order
            .get(node.as_str())
            .is_some_and(|position| position > rank)
        {
            source.insert_str(span(&section).start, &format!("{block}{newline}{newline}"));
            return Ok(());
        }
        previous = Some(span(&section).end);
    }
    source.insert_str(
        previous.ok_or("Racine de scène manquante.")?,
        &format!("{newline}{newline}{block}"),
    );
    Ok(())
}

pub struct ChildParent<'a> {
    pub path: &'a str,
    pub index: usize,
    pub id: Option<i64>,
    pub base_ids: &'a [i64],
}

pub(super) fn section_at(source: &str, path: &str) -> Option<Section> {
    resource::parse(source)
        .file()
        .sections()
        .find(|section| scene_node_path(section).as_deref() == Some(path))
}
