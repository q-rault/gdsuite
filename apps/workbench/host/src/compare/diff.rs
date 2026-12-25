//! The differences between two versions of a scene, node by node. A node is
//! the same one by its `unique_id`, else by its path, else because all it
//! holds is the same under another name or another parent.

use super::scene::{Node, read};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Added,
    Removed,
    Changed,
}

/// One property, as each version writes it; none when it is the default.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Change {
    pub(crate) name: String,
    pub(crate) before: Option<String>,
    pub(crate) after: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeDiff {
    pub(crate) kind: Kind,
    /// The path of the node in each version.
    pub(crate) old: Option<String>,
    pub(crate) new: Option<String>,
    pub(crate) class: String,
    pub(crate) changes: Vec<Change>,
}

impl NodeDiff {
    /// The path to show: the one of today, or the last one it had.
    pub(crate) fn path(&self) -> &str {
        self.new.as_deref().or(self.old.as_deref()).unwrap_or_default()
    }
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or(if path == "." { "" } else { "." }, |(parent, _)| parent)
}

/// For each new node, the old node it was.
fn matches(old: &[Node], new: &[Node]) -> Vec<Option<usize>> {
    let mut found = vec![None; new.len()];
    let mut taken = HashSet::new();
    let unique = |nodes: &[Node]| {
        let mut ids: HashMap<String, Option<usize>> = HashMap::new();
        for (index, node) in nodes.iter().enumerate() {
            if let Some(id) = &node.id {
                ids.entry(id.clone()).and_modify(|index| *index = None).or_insert(Some(index));
            }
        }
        ids
    };
    let (old_ids, new_ids) = (unique(old), unique(new));
    for (id, index) in &new_ids {
        if let (Some(index), Some(Some(before))) = (index, old_ids.get(id)) {
            found[*index] = Some(*before);
            taken.insert(*before);
        }
    }
    let paths: HashMap<&str, usize> = old.iter().enumerate().map(|(index, node)| (node.path.as_str(), index)).collect();
    for (index, node) in new.iter().enumerate() {
        if found[index].is_none()
            && let Some(before) = paths.get(node.path.as_str()).filter(|before| !taken.contains(*before))
            // The same place with another id and another class is another node.
            && (node.id.is_none() || old[*before].id.is_none() || old[*before].class == node.class)
        {
            found[index] = Some(*before);
            taken.insert(*before);
        }
    }
    // Without ids: renamed under the same parent, or moved with the same name.
    for index in 0..new.len() {
        if found[index].is_some() {
            continue;
        }
        let node = &new[index];
        let above = new.iter().position(|other| other.path == parent(&node.path)).and_then(|above| found[above]).map(|above| old[above].path.clone());
        let same = |before: &Node| {
            before.id.is_none()
                && before.class == node.class
                && before.instance == node.instance
                && before.properties == node.properties
                && (before.name == node.name || above.as_deref() == Some(parent(&before.path)))
        };
        let mut candidates = (0..old.len()).filter(|before| !taken.contains(before) && same(&old[*before]));
        if let (Some(before), None) = (candidates.next(), candidates.next()) {
            found[index] = Some(before);
            taken.insert(before);
        }
    }
    found
}

/// The nodes that changed place among the children that both versions have.
fn reordered(old: &[Node], new: &[Node], found: &[Option<usize>]) -> HashSet<usize> {
    let mut families: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    for (index, before) in found.iter().enumerate() {
        let Some(before) = *before else { continue };
        // A node that another scene provides keeps that scene's order.
        if !new[index].class.is_empty() || new[index].instance.is_some() {
            families.entry(parent(&new[index].path)).or_default().push((index, before));
        }
    }
    let mut moved = HashSet::new();
    for family in families.into_values() {
        let above = |node: &Node| parent(&node.path).to_owned();
        let Some(home) = family.first().map(|(_, before)| above(&old[*before])) else { continue };
        let family: Vec<_> = family.into_iter().filter(|(_, before)| above(&old[*before]) == home).collect();
        // The longest run still in order stays; the others moved.
        let mut ends: Vec<usize> = Vec::new();
        let mut previous = vec![None; family.len()];
        for (at, (_, before)) in family.iter().enumerate() {
            let place = ends.partition_point(|end| family[*end].1 < *before);
            previous[at] = place.checked_sub(1).map(|place| ends[place]);
            if place == ends.len() { ends.push(at) } else { ends[place] = at }
        }
        let mut kept = HashSet::new();
        let mut last = ends.last().copied();
        while let Some(at) = last {
            kept.insert(at);
            last = previous[at];
        }
        moved.extend(family.iter().enumerate().filter(|(at, _)| !kept.contains(at)).map(|(_, (index, _))| *index));
    }
    moved
}

fn short(value: f64) -> String {
    let rounded = (value * 1e4).round() / 1e4;
    if rounded == 0. { "0".into() } else { rounded.to_string() }
}

/// An angle, as the inspector shows it.
fn degrees(value: &str) -> String {
    value.parse::<f64>().map_or_else(|_| value.to_owned(), |angle| format!("{}°", short(angle.to_degrees())))
}

/// The position, the rotation and the scale of a `Transform3D(…)`.
fn axes(value: &str) -> Option<[[f64; 3]; 3]> {
    let numbers: Vec<f64> = value.strip_prefix("Transform3D(")?.strip_suffix(')')?.split(',').map(|number| number.trim().parse().ok()).collect::<Option<_>>()?;
    let [xx, yx, zx, xy, yy, zy, xz, yz, zz, px, py, pz] = numbers.try_into().ok()?;
    let length = |a: f64, b: f64, c: f64| (a * a + b * b + c * c).sqrt();
    let flip = xx * (yy * zz - zy * yz) - yx * (xy * zz - zy * xz) + zx * (xy * yz - yy * xz);
    let sign = if flip < 0. { -1. } else { 1. };
    let scale = [length(xx, xy, xz) * sign, length(yx, yy, yz) * sign, length(zx, zy, zz) * sign];
    if scale.iter().any(|scale| scale.abs() < 1e-9) {
        return None;
    }
    // Godot's order of the angles: Y, X, then Z.
    let sine = zy / scale[2];
    let turned = if sine.abs() > 1. - 1e-9 {
        [-sine.signum() * std::f64::consts::FRAC_PI_2, sine.signum() * -(yx / scale[1]).atan2(xx / scale[0]), 0.]
    } else {
        [(-sine).asin(), (zx / scale[2]).atan2(zz / scale[2]), (xy / scale[0]).atan2(yy / scale[1])]
    };
    Some([[px, py, pz], turned.map(f64::to_degrees), scale])
}

/// What moved, turned or grew, rather than twelve numbers.
fn transform_parts(before: Option<&str>, after: Option<&str>) -> Option<Vec<Change>> {
    const REST: &str = "Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)";
    let (before, after) = (axes(before.unwrap_or(REST))?, axes(after.unwrap_or(REST))?);
    let show = |axes: [f64; 3], unit: &str| axes.map(|axis| format!("{}{unit}", short(axis))).join(" ; ");
    let parts = [("Position", ""), ("Rotation", "°"), ("Échelle", "")];
    let changes: Vec<_> = parts
        .iter()
        .zip(before.into_iter().zip(after))
        .map(|((name, unit), (before, after))| Change { name: (*name).into(), before: Some(show(before, unit)), after: Some(show(after, unit)) })
        .filter(|change| change.before != change.after)
        .collect();
    (!changes.is_empty()).then_some(changes)
}

fn properties(old: &Node, new: &Node) -> Vec<Change> {
    let before: HashMap<&str, &str> = old.properties.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
    let after: HashMap<&str, &str> = new.properties.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
    let mut changes: Vec<Change> = Vec::new();
    let keys = new.properties.iter().chain(old.properties.iter().filter(|(key, _)| !after.contains_key(key.as_str()))).map(|(key, _)| key.as_str());
    for key in keys {
        let (before, after) = (before.get(key), after.get(key));
        if before == after {
            continue;
        }
        // A resource that came or went says enough: its own values follow.
        let inside = |change: &Change| (change.before.is_none() || change.after.is_none()) && key.strip_prefix(&change.name).is_some_and(|rest| rest.starts_with(['›', '[']));
        if (before.is_none() || after.is_none()) && changes.iter().any(inside) {
            continue;
        }
        if key == "transform"
            && let Some(parts) = transform_parts(before.copied(), after.copied())
        {
            changes.extend(parts);
            continue;
        }
        let shown = |value: &&str| if key == "rotation" { degrees(value) } else { (*value).to_owned() };
        changes.push(Change { name: key.into(), before: before.map(shown), after: after.map(shown) });
    }
    changes
}

/// What changed from `old` to `new`, in the order of the tree. A removed node
/// comes after the rest of its parent.
pub(crate) fn diff(old: &str, new: &str) -> Result<Vec<NodeDiff>, String> {
    let (old, new) = (read(old)?, read(new)?);
    let found = matches(&old, &new);
    let moved = reordered(&old, &new, &found);
    let kept: HashMap<&str, &str> = found.iter().enumerate().filter_map(|(index, before)| Some((old[(*before)?].path.as_str(), new[index].path.as_str()))).collect();
    let what = |node: &Node| match &node.instance {
        Some(scene) => scene.rsplit('/').next().unwrap_or(scene).to_owned(),
        None => node.class.clone(),
    };
    let mut nodes = Vec::new();
    for (index, node) in new.iter().enumerate() {
        let Some(before) = found[index].map(|before| &old[before]) else {
            nodes.push(NodeDiff { kind: Kind::Added, old: None, new: Some(node.path.clone()), class: what(node), changes: Vec::new() });
            continue;
        };
        let mut changes = Vec::new();
        let mut change = |name: &str, before: &str, after: &str| {
            if before != after {
                changes.push(Change { name: name.into(), before: Some(before.into()), after: Some(after.into()) });
            }
        };
        change("Nom", &before.name, &node.name);
        // A child of a renamed node did not move.
        let above = parent(&before.path);
        if kept.get(above).copied().unwrap_or(above) != parent(&node.path) {
            change("Parent", above, parent(&node.path));
        }
        change("Type", &what(before), &what(node));
        if moved.contains(&index) {
            changes.push(Change { name: "Ordre".into(), before: None, after: Some("déplacé parmi ses voisins".into()) });
        }
        changes.extend(properties(before, node));
        if !changes.is_empty() {
            nodes.push(NodeDiff { kind: Kind::Changed, old: Some(before.path.clone()), new: Some(node.path.clone()), class: what(node), changes });
        }
    }
    let used: HashSet<usize> = found.iter().flatten().copied().collect();
    for (_, node) in old.iter().enumerate().filter(|(index, _)| !used.contains(index)) {
        // Under its parent as it is named today.
        let above = parent(&node.path);
        let shown = kept.get(above).copied().unwrap_or(above).to_owned();
        let removed = NodeDiff { kind: Kind::Removed, old: Some(node.path.clone()), new: None, class: what(node), changes: Vec::new() };
        let within = |diff: &NodeDiff| diff.path() == shown || diff.path().starts_with(&format!("{shown}/")) || (diff.kind == Kind::Removed && diff.path() == above);
        let at = nodes.iter().rposition(within).map_or(nodes.len(), |at| at + 1);
        nodes.insert(at, removed);
    }
    Ok(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(old: &str, new: &str) -> Vec<String> {
        let show = |value: &Option<String>| value.clone().unwrap_or_else(|| "-".into());
        diff(old, new)
            .unwrap()
            .into_iter()
            .map(|node| {
                let changes: Vec<_> = node.changes.iter().map(|change| format!("{}: {} > {}", change.name, show(&change.before), show(&change.after))).collect();
                format!("{:?} {} [{}]", node.kind, node.path(), changes.join("; "))
            })
            .collect()
    }

    const OLD: &str = "[gd_scene format=3]\n\n[sub_resource type=\"BoxMesh\" id=\"Box_a\"]\nsize = Vector3(1, 1, 1)\n\n[node name=\"Root\" type=\"Node3D\" unique_id=1]\n\n[node name=\"A\" type=\"MeshInstance3D\" parent=\".\" unique_id=2]\nmesh = SubResource(\"Box_a\")\n\n[node name=\"Kid\" type=\"Node3D\" parent=\"A\" unique_id=3]\n\n[node name=\"B\" type=\"Node3D\" parent=\".\" unique_id=4]\nvisible = false\n";

    #[test]
    fn follows_nodes_by_their_id() {
        let new = OLD.replace("Box_a", "Box_z").replace("Vector3(1, 1, 1)", "Vector3(2, 1, 1)").replace("name=\"A\"", "name=\"Crate\"").replace("parent=\"A\"", "parent=\"Crate\"").replace("visible = false\n", "");
        assert_eq!(lines(OLD, &new), ["Changed Crate [Nom: A > Crate; mesh›size: Vector3(1, 1, 1) > Vector3(2, 1, 1)]", "Changed B [visible: false > -]"]);
        assert!(lines(OLD, &OLD.replace("Box_a", "Box_other")).is_empty(), "a new id is no change");
    }

    #[test]
    fn tells_moves_from_removals_and_additions() {
        let new = OLD.replace("[node name=\"Kid\" type=\"Node3D\" parent=\"A\" unique_id=3]\n\n", "").replace("mesh = SubResource(\"Box_a\")\n", "")
            + "\n[node name=\"Kid\" type=\"Node3D\" parent=\"B\" unique_id=3]\n\n[node name=\"New\" type=\"Node3D\" parent=\".\" unique_id=9]\n";
        assert_eq!(lines(OLD, &new), ["Changed A [mesh: BoxMesh > -]", "Changed B/Kid [Parent: A > B]", "Added New []"]);
        let gone = OLD.split("[node name=\"A\"").next().unwrap().to_owned() + "[node name=\"B\" type=\"Node3D\" parent=\".\" unique_id=4]\nvisible = false\n";
        assert_eq!(lines(OLD, &gone), ["Removed A []", "Removed A/Kid []"]);
    }

    #[test]
    fn tells_what_a_transform_did() {
        let turned = OLD.replace("visible = false", "visible = false\ntransform = Transform3D(0, 0, 2, 0, 2, 0, -2, 0, 0, 1, 2.5, 0)");
        assert_eq!(lines(OLD, &turned), ["Changed B [Position: 0 ; 0 ; 0 > 1 ; 2.5 ; 0; Rotation: 0° ; 0° ; 0° > 0° ; 90° ; 0°; Échelle: 1 ; 1 ; 1 > 2 ; 2 ; 2]"]);
        let tilted = axes("Transform3D(1, 0, 0, 0, 0.8660254, -0.5, 0, 0.5, 0.8660254, 0, 0, 0)").unwrap();
        assert_eq!(tilted[1].map(short), ["30", "0", "0"]);
        assert_eq!(degrees("1.5707964"), "90°");
    }

    #[test]
    fn follows_a_scene_from_before_ids() {
        let plain = |text: &str| ["1", "2", "3", "4"].iter().fold(text.to_owned(), |text, id| text.replace(&format!(" unique_id={id}]"), "]"));
        assert!(lines(&plain(OLD), OLD).is_empty(), "ids alone are no change");
        assert_eq!(lines(&plain(OLD), &plain(OLD).replace("name=\"B\"", "name=\"Door\"")), ["Changed Door [Nom: B > Door]"]);
    }

    #[test]
    fn tells_the_node_that_changed_place_among_its_neighbours() {
        let scene = |names: &[&str]| {
            let nodes: Vec<_> = names.iter().map(|name| format!("[node name=\"{name}\" type=\"Node3D\" parent=\".\"]\n")).collect();
            format!("[gd_scene format=3]\n\n[node name=\"Root\" type=\"Node3D\"]\n\n{}", nodes.join("\n"))
        };
        assert_eq!(lines(&scene(&["A", "B", "C", "D"]), &scene(&["D", "A", "B", "C"])), ["Changed D [Ordre: - > déplacé parmi ses voisins]"]);
        assert!(lines(&scene(&["A", "C"]), &scene(&["A", "B", "C"])).iter().all(|line| line.starts_with("Added B")));
    }
}
