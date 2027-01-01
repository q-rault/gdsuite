use super::names::free_name;
use super::{SceneChange, SceneOperation, is_local_section, scene_node_path, span};
use gdsyntax::resource::{self, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

pub(super) fn plan(
    text: &str,
    selection: &[String],
    live_paths: &[String],
) -> Result<SceneChange, String> {
    if selection.is_empty() || selection.iter().any(|path| path == ".") {
        return Err("Sélectionnez des nœuds locaux autres que la racine.".into());
    }
    let parsed = resource::parse(text);
    let sections = parsed.file().sections().collect::<Vec<_>>();
    let mut nodes = HashMap::new();
    let mut occupied = live_paths
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let mut ids = HashSet::new();
    let mut insertion = 0;
    for section in &sections {
        let Some(path) = scene_node_path(section) else {
            continue;
        };
        insertion = span(section).end;
        if let Some(id) = section.field("unique_id").and_then(|value| value.as_int()) {
            ids.insert(id);
        }
        if nodes.insert(path, section).is_some() {
            return Err("La scène contient des chemins de nœuds ambigus.".into());
        }
    }
    occupied.extend(nodes.keys().map(String::as_str));
    // In the order of the tree, not of the clicks.
    let mut roots = duplication_roots(selection);
    roots.sort_by_key(|path| nodes.get(*path).map(|node| span(*node).start));
    let mut replacement_roots = HashMap::new();
    let mut copies: Vec<String> = Vec::new();
    // For each parent, the last node to copy, which the copies follow, and the first sections of these.
    let mut groups: BTreeMap<&str, (&str, Vec<&str>)> = BTreeMap::new();
    for path in roots {
        if !nodes
            .get(path)
            .is_some_and(|node| is_local_section(node) || is_instance(node))
        {
            return Err(format!("Le nœud {path} est hérité ou en lecture seule."));
        }
        let (parent, name) = split_path(path);
        let name = free_name(name, |name| {
            let copy = join_path(parent, name);
            occupied.contains(copy.as_str()) || copies.contains(&copy)
        });
        let copy = join_path(parent, &name);
        copies.push(copy.clone());
        replacement_roots.insert(path, copy);
        let group = groups.entry(parent).or_insert((path, Vec::new()));
        group.0 = path;
        group.1.push(path);
    }

    let root_paths = replacement_roots.keys().copied().collect::<HashSet<_>>();
    let mut remapped = HashMap::new();
    for path in nodes.keys() {
        let original_root = root_paths
            .get(path.as_str())
            .copied()
            .or_else(|| selected_ancestor(path, &root_paths));
        if let Some(root) = original_root {
            remapped.insert(
                path.as_str(),
                format!("{}{}", replacement_roots[root], &path[root.len()..]),
            );
        }
    }

    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut output_edits = Vec::new();
    let mut places = HashMap::new();
    for (parent, (last, copied)) in &groups {
        places.insert(*parent, super::order::after(text, &sections, last, copied.len(), &mut output_edits)?);
    }
    let mut node_blocks: HashMap<&str, Vec<String>> = HashMap::new();
    let mut connections = Vec::new();
    let mut editable = Vec::new();
    let mut editable_end = 0;
    let mut connection_end = insertion;
    let mut id = 1;
    for section in &sections {
        if let Some(path) = scene_node_path(section)
            && let Some(copy) = remapped.get(path.as_str())
        {
            if !supports_node_copy(section, &path, &nodes, &remapped)
                || section
                    .property("unique_name_in_owner")
                    .is_some_and(|value| value.as_bool() == Some(true))
            {
                return Err(format!(
                    "Le sous-arbre contient un nœud en lecture seule ou à nom unique ({path})."
                ));
            }
            let mut edits = Vec::new();
            if replacement_roots.contains_key(path.as_str()) {
                let (_, name) = split_path(copy);
                replace_string_field(section, "name", name, &mut edits);
            } else {
                let (parent, _) = split_path(copy);
                replace_string_field(section, "parent", parent, &mut edits);
            }
            if let Some(owner) = section.field_str("owner")
                && let Some(owner) = remap_scene_path(&owner, &remapped)
            {
                replace_string_field(section, "owner", &owner, &mut edits);
            }
            if let Some(value) = section.field("unique_id") {
                while ids.contains(&id) {
                    id += 1;
                }
                edits.push((span(&value), id.to_string()));
                ids.insert(id);
            }
            for property in section.properties() {
                if let Some(value) = property.value() {
                    remap_value(&value, &path, copy, &remapped, &mut edits);
                }
            }
            let root = *root_paths.iter().find(|root| path.strip_prefix(**root).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))).expect("a node to copy");
            let (parent, _) = split_path(root);
            let mut block = copy_block(text, span(section), edits);
            if let Some(nth) = groups[parent].1.iter().position(|root| *root == path) {
                block = places[parent].place(&block, nth)?;
            }
            node_blocks.entry(parent).or_default().push(block);
        } else if section.name().as_deref() == Some("connection") {
            connection_end = span(section).end;
            let Some(source) = section.field_str("from") else {
                continue;
            };
            let Some(source) = remap_scene_path(&source, &remapped) else {
                continue;
            };
            let mut edits = Vec::new();
            replace_string_field(section, "from", &source, &mut edits);
            if let Some(target) = section.field_str("to")
                && let Some(target) = remap_scene_path(&target, &remapped)
            {
                replace_string_field(section, "to", &target, &mut edits);
            }
            connections.push(copy_block(text, span(section), edits));
        } else if section.name().as_deref() == Some("editable") {
            editable_end = span(section).end;
            if let Some(path) = section.field_str("path")
                && let Some(path) = remap_scene_path(&path, &remapped)
            {
                let mut edits = Vec::new();
                replace_string_field(section, "path", &path, &mut edits);
                editable.push(copy_block(text, span(section), edits));
            }
        }
    }

    let mut output = text.to_owned();
    let gap = newline.repeat(2);
    if !editable.is_empty() {
        output.insert_str(
            editable_end,
            &format!("{gap}{}{newline}", editable.join(&gap)),
        );
    }
    if !connections.is_empty() {
        output.insert_str(
            connection_end,
            &format!("{gap}{}{newline}", connections.join(&gap)),
        );
    }
    for (parent, blocks) in node_blocks {
        let at = places[parent].at;
        output_edits.push((at..at, format!("{gap}{}", blocks.join(&gap))));
    }
    // The connections and the instances come after the nodes: these places did not move.
    output_edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, text) in output_edits {
        output.replace_range(range, &text);
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une copie valide de la sélection.".into());
    }
    Ok(SceneChange {
        text: output,
        before: selection.to_vec(),
        after: copies,
        operation: SceneOperation::Duplicate,
        file: None,
    })
}

pub(super) fn is_instance(section: &resource::Section) -> bool {
    section.field("instance_placeholder").is_none()
        && section.field("instance").is_some_and(|value| {
            value.ext_resource_id().is_some() || value.sub_resource_id().is_some()
        })
}

pub(super) fn supports_node_copy(
    section: &resource::Section,
    path: &str,
    nodes: &HashMap<String, &resource::Section>,
    remapped: &HashMap<&str, String>,
) -> bool {
    if is_local_section(section) || is_instance(section) {
        return true;
    }
    if section.field("instance_placeholder").is_some() {
        return false;
    }
    // Untyped rows can carry overrides for descendants of an instance copied with them.
    let mut path = path;
    while let Some((parent, _)) = path.rsplit_once('/') {
        if !remapped.contains_key(parent) {
            break;
        }
        if nodes
            .get(parent)
            .is_some_and(|section| is_instance(section))
        {
            return true;
        }
        path = parent;
    }
    false
}

pub(super) fn remap_scene_path(path: &str, nodes: &HashMap<&str, String>) -> Option<String> {
    let mut ancestor = path;
    loop {
        if let Some(copy) = nodes.get(ancestor) {
            return Some(format!("{copy}{}", &path[ancestor.len()..]));
        }
        (ancestor, _) = ancestor.rsplit_once('/')?;
    }
}

pub(super) fn split_path(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or((".", path))
}

pub(super) fn join_path(parent: &str, name: &str) -> String {
    if parent == "." {
        name.into()
    } else {
        format!("{parent}/{name}")
    }
}

pub fn duplication_roots(selection: &[String]) -> Vec<&str> {
    let selected = selection.iter().map(String::as_str).collect::<HashSet<_>>();
    selection
        .iter()
        .map(String::as_str)
        .filter(|path| selected_ancestor(path, &selected).is_none())
        .collect()
}

fn selected_ancestor<'a>(path: &'a str, selected: &HashSet<&str>) -> Option<&'a str> {
    let (parent, _) = path.rsplit_once('/')?;
    if selected.contains(parent) {
        Some(parent)
    } else {
        selected_ancestor(parent, selected)
    }
}

pub(super) fn copy_block(text: &str, range: Range<usize>, mut edits: Vec<(Range<usize>, String)>) -> String {
    let mut copy = text[range.clone()].to_owned();
    edits.sort_unstable_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (span, value) in edits {
        copy.replace_range(span.start - range.start..span.end - range.start, &value);
    }
    copy.trim_end_matches(['\r', '\n']).to_owned()
}

pub(super) fn replace_string_field(
    section: &resource::Section,
    field: &str,
    value: &str,
    edits: &mut Vec<(Range<usize>, String)>,
) {
    if let Some(old) = section.field(field) {
        edits.push((span(&old), serde_json::json!(value).to_string()));
    }
}

pub(super) fn remap_value(
    value: &Value,
    origin: &str,
    copy: &str,
    nodes: &HashMap<&str, String>,
    edits: &mut Vec<(Range<usize>, String)>,
) {
    visit_paths(value, &mut |path, argument| {
        if let Some(remapped) = remap_path(origin, copy, &path, nodes)
            && remapped != path
        {
            edits.push((span(argument), serde_json::json!(remapped).to_string()));
        }
    });
}

pub(super) fn visit_paths(value: &Value, visit: &mut impl FnMut(String, &Value)) {
    if let Some(path) = value.node_path() {
        if let Some(argument) = value.items().first() {
            visit(path, argument);
        }
        return;
    }
    let entries = value.entries();
    if entries.is_empty() {
        for item in value.items() {
            visit_paths(&item, visit);
        }
    } else {
        for entry in entries {
            for item in [entry.key(), entry.value()].into_iter().flatten() {
                visit_paths(&item, visit);
            }
        }
    }
}

fn remap_path(
    origin: &str,
    copy: &str,
    path: &str,
    nodes: &HashMap<&str, String>,
) -> Option<String> {
    let suffix = path.find(':').map_or("", |index| &path[index..]);
    let target = resolve_scene_path(origin, path)?;
    let target = remap_scene_path(&target, nodes)?;
    let dest = target.split('/').collect::<Vec<_>>();
    let source = copy
        .split('/')
        .filter(|part| *part != ".")
        .collect::<Vec<_>>();
    let common = source.iter().zip(&dest).take_while(|(a, b)| a == b).count();
    let relative = std::iter::repeat_n("..", source.len() - common)
        .chain(dest[common..].iter().copied())
        .collect::<Vec<_>>()
        .join("/");
    Some(format!(
        "{}{suffix}",
        if relative.is_empty() { "." } else { &relative }
    ))
}

/// Resolves scene-relative paths to the same spelling used by section headers.
pub(super) fn resolve_scene_path(origin: &str, path: &str) -> Option<String> {
    let names = path.split(':').next().unwrap_or_default();
    if names.is_empty()
        || names.starts_with('/')
        || names.split('/').any(|name| name.starts_with('%'))
    {
        return None;
    }
    let mut target = origin
        .split('/')
        .filter(|part| *part != ".")
        .collect::<Vec<_>>();
    for part in names.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                target.pop()?;
            }
            name => target.push(name),
        }
    }
    Some(if target.is_empty() {
        ".".into()
    } else {
        target.join("/")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = r#"[gd_scene format=3]

[node name="World" type="Node3D" unique_id=1]

[node name="A" type="Node3D" parent="." unique_id=2]
metadata/target = NodePath("../B/N:position.x")

[node name="Child" type="Node3D" parent="A" unique_id=3]
metadata/refs = {"peer": [NodePath("../../B/N")]}
metadata/sibling = NodePath("../..")

[node name="B" type="Node3D" parent="." unique_id=4]

[node name="N" type="Node3D" parent="B" unique_id=5]

[connection signal="tree_entered" from="A/Child" to="B/N" method="show"]
"#;

    #[test]
    fn copies_roots_once_and_remaps_references_between_them() {
        let selection = ["A", "A/Child", "B"].map(str::to_owned);
        let existing = ["A2".to_owned()];
        let result = plan(SCENE, &selection, &existing).unwrap();
        assert_eq!(result.after, ["A3", "B2"]);
        let parsed = resource::parse(&result.text);
        let sections = parsed.file().sections().collect::<Vec<_>>();
        let by_path = |path| {
            sections
                .iter()
                .find(|node| scene_node_path(node).as_deref() == Some(path))
                .unwrap()
        };
        assert_eq!(by_path("A").field("unique_id").unwrap().as_int(), Some(2));
        assert_eq!(
            by_path("A3")
                .property("metadata/target")
                .unwrap()
                .node_path()
                .as_deref(),
            Some("../B2/N:position.x")
        );
        let child = by_path("A3/Child");
        assert_eq!(
            child
                .property("metadata/sibling")
                .unwrap()
                .node_path()
                .as_deref(),
            Some("../..")
        );
        assert!(
            result
                .text
                .contains(r#"metadata/refs = {"peer": [NodePath("../../B2/N")]}"#)
        );
        assert!(
            result
                .text
                .contains(r#"from="A3/Child" to="B2/N" method="show""#)
        );
        let ids = sections
            .iter()
            .filter_map(|section| section.field("unique_id")?.as_int())
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len());
        assert_eq!(ids.len(), 9);
    }

    fn paths(text: &str) -> Vec<String> {
        resource::parse(text).file().sections().filter_map(|section| scene_node_path(&section)).collect()
    }

    /// As the real Godot 4.8 does: after the last node chosen of each parent, in the order of the tree.
    #[test]
    fn copies_follow_the_last_node_chosen_under_their_parent() {
        let scene = "[gd_scene format=3]\n\n[node name=\"W\" type=\"Node\"]\n\n[node name=\"A\" type=\"Node\" parent=\".\"]\n\n[node name=\"In\" type=\"Node\" parent=\"A\"]\n\n[node name=\"A2\" type=\"Node\" parent=\".\"]\n\n[node name=\"B\" type=\"Node\" parent=\".\"]\n";
        let copied = |selection: &[&str]| {
            let selection: Vec<String> = selection.iter().map(|path| (*path).to_owned()).collect();
            plan(scene, &selection, &[]).unwrap()
        };
        let one = copied(&["A"]);
        assert_eq!(paths(&one.text), [".", "A", "A/In", "A3", "A3/In", "A2", "B"]);
        assert!(one.text.contains("parent=\"A\"]\n\n[node name=\"A3\" type=\"Node\" parent=\".\"]\n\n[node name=\"In\" type=\"Node\" parent=\"A3\"]\n\n[node name=\"A2\""), "{}", one.text);
        let two = copied(&["A2", "A"]);
        assert_eq!(two.after, ["A3", "A4"]);
        assert_eq!(paths(&two.text), [".", "A", "A/In", "A2", "A3", "A3/In", "A4", "B"]);
        let apart = copied(&["A2", "A/In"]);
        assert_eq!(paths(&apart.text), [".", "A", "A/In", "A/In2", "A2", "A3", "B"]);
        assert!(copied(&["B"]).text.ends_with("[node name=\"B2\" type=\"Node\" parent=\".\"]\n"));
    }

    /// An inherited scene writes the place of each node: the copy and the next ones get theirs.
    #[test]
    fn a_copy_in_an_inherited_scene_has_its_own_place() {
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://base.tscn\" id=\"1\"]\n\n[node name=\"W\" instance=ExtResource(\"1\")]\n\n[node name=\"Base\" parent=\".\" index=\"0\"]\nvisible = false\n\n[node name=\"A\" type=\"Node\" parent=\".\" index=\"1\" unique_id=3]\n\n[node name=\"B\" type=\"Node\" parent=\".\" index=\"2\" unique_id=4]\n";
        let text = plan(scene, &["A".into()], &[]).unwrap().text;
        assert_eq!(paths(&text), [".", "Base", "A", "A2", "B"]);
        for header in ["name=\"Base\" parent=\".\" index=\"0\"]", "name=\"A\" type=\"Node\" parent=\".\" index=\"1\"", "name=\"A2\" type=\"Node\" parent=\".\" index=\"2\"", "name=\"B\" type=\"Node\" parent=\".\" index=\"3\""] {
            assert!(text.contains(header), "{header}\n{text}");
        }
    }

    #[test]
    fn keeps_links_to_nodes_outside_the_single_duplicated_subtree() {
        let selection = ["A".to_owned()];
        let result = plan(SCENE, &selection, &[]).unwrap();
        assert_eq!(result.after, ["A2"]);
        assert!(
            result
                .text
                .contains(r#"from="A2/Child" to="B/N" method="show""#)
        );
        assert_eq!(
            result
                .text
                .matches(r#"NodePath("../B/N:position.x")"#)
                .count(),
            2
        );
        assert!(!result.text.contains(r#"name="B2""#));
    }

    #[test]
    fn refuses_unsupported_subtrees_without_copying_part_of_the_selection() {
        let selection = ["A", "B"].map(str::to_owned);
        let source = SCENE.replace(
            r#"name="Child" type="Node3D" parent="A""#,
            r#"name="Child" parent="A" instance_placeholder="res://child.tscn""#,
        );
        assert!(plan(&source, &selection, &[]).is_err());
        let source = SCENE.replace(
            "metadata/sibling",
            "unique_name_in_owner = true\nmetadata/sibling",
        );
        assert!(plan(&source, &selection, &[]).is_err());
        assert!(plan(SCENE, &[".".into()], &[]).is_err());
    }
}
