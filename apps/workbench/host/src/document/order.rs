//! The place of nodes among their siblings, which is the order of their
//! sections. In 2D it is what draws over what, and in a container, the layout.

use super::duplicate::{duplication_roots, is_instance, replace_string_field, split_path};
use super::{SceneChange, SceneOperation, is_local_section, scene_node_path, span};
use gdsyntax::resource::{self, Section};
use std::collections::HashSet;
use std::ops::Range;

fn within(path: &str, root: &str) -> bool {
    path.strip_prefix(root).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Where new nodes go to come right after their sibling `anchor`.
pub(super) struct After {
    /// The end of its section, and of those of its children that follow it.
    pub(super) at: usize,
    /// The place of the first one, when the scene writes them: an inherited scene does.
    index: Option<i64>,
}

impl After {
    /// Gives `block`, the section of a new node, its place: `nth` among the new ones.
    pub(super) fn place(&self, block: &str, nth: usize) -> Result<String, String> {
        let index = self.index.map(|index| format!("\"{}\"", index + nth as i64));
        super::tree::header_field(block, "index", index.as_deref(), &["unique_id", "node_paths", "groups", "instance_placeholder", "instance"])
    }
}

fn index_of(section: &Section) -> Option<i64> {
    section.field_str("index")?.parse().ok()
}

/// Makes room for `count` nodes after `anchor`: `edits` moves the siblings whose place is written.
pub(super) fn after(text: &str, sections: &[Section], anchor: &str, count: usize, edits: &mut Vec<(Range<usize>, String)>) -> Result<After, String> {
    let first = sections.iter().position(|section| scene_node_path(section).as_deref() == Some(anchor)).ok_or("Ce nœud est hérité ou en lecture seule.")?;
    let last = sections[first..].iter().take_while(|section| scene_node_path(section).is_some_and(|path| within(&path, anchor))).last().expect("the anchor itself");
    let range = span(last);
    let index = index_of(&sections[first]).map(|index| index + 1);
    if let Some(index) = index {
        for section in sections {
            if scene_node_path(section).is_some_and(|path| path != "." && split_path(&path).0 == split_path(anchor).0)
                && let Some(old) = index_of(section).filter(|old| *old >= index)
            {
                replace_string_field(section, "index", &(old + count as i64).to_string(), edits);
            }
        }
    }
    Ok(After { at: range.start + text[range].trim_end().len(), index })
}

/// Moves each selected node before its previous sibling, or after the next
/// one. Selected neighbours keep their order. `None` when they are at the end.
pub(super) fn plan(text: &str, selection: &[String], up: bool) -> Result<Option<SceneChange>, String> {
    if selection.is_empty() || selection.iter().any(|path| path == ".") {
        return Err("Sélectionnez des nœuds locaux autres que la racine.".into());
    }
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let first = sections.iter().position(|section| section.name().as_deref() == Some("node")).ok_or("La scène n’a pas de nœud.")?;
    let nodes: Vec<&Section> = sections[first..].iter().take_while(|section| section.name().as_deref() == Some("node")).collect();
    let paths: Vec<String> = nodes.iter().map(|section| scene_node_path(section).ok_or("La scène contient un nœud illisible.")).collect::<Result<_, _>>()?;
    if paths.iter().collect::<HashSet<_>>().len() != paths.len() || sections[first + nodes.len()..].iter().any(|section| section.name().as_deref() == Some("node")) {
        return Err("L’ordre des nœuds de cette scène ne se modifie pas avec certitude.".into());
    }
    let movable = |index: usize| -> Result<(), String> {
        if !(is_local_section(nodes[index]) || is_instance(nodes[index])) || nodes[index].field("index").is_some() {
            return Err(format!("La place de {} vient d’une autre scène.", paths[index]));
        }
        Ok(())
    };

    let mut order: Vec<usize> = (0..nodes.len()).collect();
    let mut roots = duplication_roots(selection)
        .into_iter()
        .map(|root| paths.iter().position(|path| path == root).ok_or_else(|| format!("Le nœud {root} est hérité ou en lecture seule.")))
        .collect::<Result<Vec<_>, _>>()?;
    roots.sort_unstable();
    if !up {
        roots.reverse();
    }
    let mut stuck = HashSet::new();
    let mut changed = false;
    for root in roots {
        movable(root)?;
        let place = order.iter().position(|index| *index == root).expect("a node of the scene");
        let sibling = |index: &&usize| split_path(&paths[**index]).0 == split_path(&paths[root]).0 && paths[**index] != ".";
        let other = if up { order[..place].iter().rev().find(sibling) } else { order[place + 1..].iter().find(sibling) };
        let Some(&other) = other.filter(|other| !stuck.contains(*other)) else {
            stuck.insert(root);
            continue;
        };
        movable(other)?;
        // The later of the two goes before the earlier one, with its children.
        let (earlier, later) = if up { (other, root) } else { (root, other) };
        let (moved, mut kept): (Vec<usize>, Vec<usize>) = order.iter().partition(|index| within(&paths[**index], &paths[later]));
        let at = kept.iter().position(|index| *index == earlier).expect("a sibling");
        kept.splice(at..at, moved);
        order = kept;
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    // Each section keeps the comments that follow it.
    let starts: Vec<usize> = nodes.iter().map(|node| span(*node).start).collect();
    let end = sections.get(first + nodes.len()).map_or(text.len(), |section| span(section).start);
    let slice = |index: usize| &text[starts[index]..starts.get(index + 1).copied().unwrap_or(end)];
    let last = slice(nodes.len() - 1);
    let tail = &last[last.trim_end().len()..];
    let gap = if text.contains("\r\n") { "\r\n\r\n" } else { "\n\n" };
    let mut output = text[..starts[0]].to_owned();
    for (place, index) in order.iter().enumerate() {
        let block = slice(*index);
        output.push_str(block.trim_end());
        output.push_str(match () {
            () if place + 1 == order.len() => tail,
            () if *index + 1 == nodes.len() => gap,
            () => &block[block.trim_end().len()..],
        });
    }
    output.push_str(&text[end..]);
    if resource::parse(&output).has_errors() {
        return Err("Impossible de changer l’ordre des nœuds dans une scène valide.".into());
    }
    Ok(Some(SceneChange { text: output, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::Order, file: None }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"W\" type=\"Node\"]\n\n[node name=\"A\" type=\"Node\" parent=\".\"]\n\n[node name=\"In\" type=\"Node\" parent=\"A\"]\nx = 1\n\n[node name=\"B\" type=\"Node\" parent=\".\"]\n\n[node name=\"C\" type=\"Node\" parent=\".\"]\n\n[node name=\"Late\" type=\"Node\" parent=\"A\"]\n\n[connection signal=\"a\" from=\"A\" to=\"B\" method=\"m\"]\n";

    fn moved(text: &str, selection: &[&str], up: bool) -> Option<(String, Vec<String>)> {
        let selection: Vec<String> = selection.iter().map(|path| (*path).to_owned()).collect();
        let text = plan(text, &selection, up).unwrap()?.text;
        let paths = resource::parse(&text).file().sections().filter_map(|section| scene_node_path(&section)).collect();
        Some((text, paths))
    }

    #[test]
    fn nodes_pass_their_siblings_with_their_children() {
        let (text, paths) = moved(SCENE, &["B"], true).unwrap();
        assert_eq!(paths, [".", "B", "A", "A/In", "C", "A/Late"]);
        assert!(text.ends_with("[node name=\"Late\" type=\"Node\" parent=\"A\"]\n\n[connection signal=\"a\" from=\"A\" to=\"B\" method=\"m\"]\n"));
        let (_, paths) = moved(SCENE, &["A"], false).unwrap();
        assert_eq!(paths, [".", "B", "A", "A/In", "C", "A/Late"]);
        let (text, paths) = moved(SCENE, &["A/Late"], true).unwrap();
        assert_eq!(paths, [".", "A", "A/Late", "A/In", "B", "C"]);
        assert!(text.contains("parent=\"A\"]\n\n[node name=\"In\"") && text.contains("[node name=\"C\" type=\"Node\" parent=\".\"]\n\n[connection"), "{text}");
        // Down, then up again: the same file.
        let (there, _) = moved(SCENE, &["B"], false).unwrap();
        assert_eq!(moved(&there, &["B"], true).unwrap().0, SCENE);
    }

    #[test]
    fn selected_neighbours_keep_their_order_and_stop_at_the_ends() {
        assert_eq!(moved(SCENE, &["B", "C"], true).unwrap().1, [".", "B", "C", "A", "A/In", "A/Late"]);
        assert_eq!(moved(SCENE, &["A", "B"], false).unwrap().1, [".", "C", "A", "A/In", "B", "A/Late"]);
        assert!(moved(SCENE, &["A", "B"], true).is_none(), "A is first: B stays behind it");
        assert!(moved(SCENE, &["C"], false).is_none());
        assert!(plan(SCENE, &[".".into()], true).is_err() && plan(SCENE, &["Z".into()], true).is_err());
    }
}
