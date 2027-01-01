//! First, without Godot: who each action is about, and the names it gives.

use super::{Action, Refusal};
use crate::SceneNode;
use crate::document::{checked_name, duplication_roots, free_name, join_path, split_path};
use crate::transform::Component;
use serde::Serialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;

/// A class that a scene may hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Class {
    /// The one of Godot, under those of the project.
    pub(crate) native: String,
    /// The script of a class of the project, and its identifier.
    pub(crate) script: Option<(String, String)>,
    pub(crate) spatial: bool,
    /// Whether the 2D view shows it.
    pub(crate) canvas: bool,
    pub(crate) control: bool,
    pub(crate) container: bool,
}

/// What the actions need to know of a node of the tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Row {
    pub(super) path: String,
    pub(super) local: bool,
    pub(super) spatial: bool,
    pub(super) canvas: bool,
    pub(super) control: bool,
    pub(super) container: bool,
    pub(super) inherited: bool,
    pub(super) base_id: i64,
    pub(super) child_count: usize,
}

/// The nodes in the order of the tree, as each action leaves them.
#[derive(Clone, Debug, Default)]
pub(super) struct Tree {
    rows: Vec<Row>,
    /// The name of the root, whose path is ".".
    root: String,
    /// The nodes that an action took away, to say so.
    gone: Vec<String>,
}

/// An action with its paths and its names, as Godot and the text of the scene take it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(super) enum Step {
    Create {
        parent: String,
        name: String,
        /// What was asked: the class of the project, or that of Godot.
        #[serde(skip)]
        asked: String,
        class: String,
        /// Its path, or nothing.
        script: String,
        #[serde(skip)]
        uid: String,
        #[serde(skip)]
        class_of: Class,
    },
    Rename {
        node: String,
        name: String,
        /// The name before its number: the document checks it too.
        #[serde(skip)]
        asked: String,
    },
    Reparent { node: String, parent: String, name: String },
    Set { node: String, property: String, value: Value },
    /// Puts a resource in a slot: a new one of the class `new`, the one of `file`, or nothing.
    Resource {
        node: String,
        property: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        new: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    Transform { node: String, parts: Vec<Part> },
    Duplicate {
        /// Without those inside another one, in the order of the tree.
        nodes: Vec<String>,
        /// The name of each copy.
        names: Vec<String>,
        #[serde(skip)]
        asked: Vec<String>,
    },
    Delete {
        nodes: Vec<String>,
        #[serde(skip)]
        asked: Vec<String>,
    },
    /// The node already has this name, or this parent.
    Nothing { node: String },
}

/// One line of the inspector, as it sends it: in 2D, Godot takes the angle in radians.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Part {
    pub(super) component: Component,
    pub(super) value: Value,
    /// What was asked, to tell it.
    #[serde(skip)]
    pub(super) asked: Value,
}

impl Step {
    /// Whether only Godot can tell what it writes.
    pub(super) fn asks_godot(&self) -> bool {
        matches!(self, Self::Reparent { .. } | Self::Set { .. } | Self::Resource { .. } | Self::Transform { .. })
    }

    /// The path that a node leaves, and the one it takes.
    pub(super) fn moved(&self) -> Option<(String, String)> {
        match self {
            Self::Rename { node, name, .. } => Some((node.clone(), join_path(split_path(node).0, name))),
            Self::Reparent { node, parent, name } => Some((node.clone(), join_path(parent, name))),
            _ => None,
        }
    }

    /// The copies that it makes, in the order of `nodes`.
    pub(super) fn copies(&self) -> Vec<(String, String)> {
        match self {
            Self::Duplicate { nodes, names, .. } => nodes.iter().zip(names).map(|(node, name)| (node.clone(), join_path(split_path(node).0, name))).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether a node goes away with it.
    pub(super) fn removes(&self, path: &str) -> bool {
        matches!(self, Self::Delete { nodes, .. } if nodes.iter().any(|node| within(path, node)))
    }
}

fn within(path: &str, top: &str) -> bool {
    top == "." || path.strip_prefix(top).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Where a path leads once a node moved.
pub(super) fn follow(path: &str, (from, to): &(String, String)) -> String {
    if from != "." && within(path, from) { format!("{to}{}", &path[from.len()..]) } else { path.to_owned() }
}

impl Tree {
    pub(super) fn new(nodes: &[SceneNode]) -> Self {
        let row = |node: &SceneNode| Row {
            path: node.path.clone(),
            local: node.local,
            spatial: node.spatial,
            canvas: node.canvas,
            control: node.control,
            container: node.container,
            inherited: node.inherited,
            base_id: node.base_id,
            child_count: node.child_count,
        };
        let root = nodes.iter().find(|node| node.path == ".").map(|node| node.name.clone()).unwrap_or_default();
        Self { rows: nodes.iter().map(row).collect(), root, gone: Vec::new() }
    }

    /// A path as a person reads it: the root has its name, and says so if one of its children has it too.
    pub(super) fn told<'a>(&'a self, path: &'a str) -> Cow<'a, str> {
        match path {
            "." if self.root.is_empty() => "la racine".into(),
            "." if self.row(&self.root).is_ok() => format!("{} (racine)", self.root).into(),
            "." => self.root.as_str().into(),
            path => path.into(),
        }
    }

    pub(super) fn paths(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.path.clone()).collect()
    }

    pub(super) fn row(&self, path: &str) -> Result<&Row, String> {
        self.rows.iter().find(|row| row.path == path).ok_or_else(|| {
            if self.gone.iter().any(|gone| within(path, gone)) {
                format!("{path} n’est plus dans la scène : une action d’avant l’a supprimé.")
            } else {
                format!("Aucun nœud {path} dans la scène.")
            }
        })
    }

    /// The root when this scene inherits another one: its nodes, as they are there.
    pub(super) fn base_ids(&self) -> Option<Vec<i64>> {
        self.rows.first().filter(|root| root.inherited)?;
        Some(self.rows.iter().filter(|row| row.inherited).map(|row| row.base_id).collect())
    }

    /// The name that a node asked as `wanted` takes under this parent.
    fn free(&self, parent: &str, wanted: &str, own: Option<&str>) -> String {
        free_name(wanted, |name| Some(name) != own && self.row(&join_path(parent, name)).is_ok())
    }

    /// The nodes to copy or to delete: each is said once, and belongs to this scene.
    fn own(&self, nodes: &[String]) -> Result<Vec<String>, String> {
        if nodes.is_empty() {
            return Err("Dites au moins un nœud.".into());
        }
        for (index, node) in nodes.iter().enumerate() {
            if node == "." {
                return Err("La racine de la scène ne peut être ni copiée ni supprimée.".into());
            }
            if nodes[..index].contains(node) {
                return Err(format!("{node} est dit deux fois."));
            }
            if !self.row(node)?.local {
                return Err(format!("{node} vient d’une autre scène : ouvrez-la pour le copier ou le supprimer."));
            }
        }
        let roots = duplication_roots(nodes);
        Ok(self.rows.iter().filter(|row| roots.contains(&row.path.as_str())).map(|row| row.path.clone()).collect())
    }

    /// How many nodes go away with these.
    pub(super) fn inside(&self, nodes: &[String]) -> usize {
        self.rows.iter().filter(|row| nodes.iter().any(|node| within(&row.path, node))).count()
    }

    fn adopt(&mut self, parent: &str, rows: Vec<Row>) {
        let last = self.rows.iter().rposition(|row| within(&row.path, parent)).map_or(self.rows.len(), |last| last + 1);
        self.rows.splice(last..last, rows);
        self.count(parent, 1);
    }

    fn count(&mut self, parent: &str, more: isize) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.path == parent) {
            row.child_count = row.child_count.saturating_add_signed(more);
        }
    }

    /// The tree once the step is done.
    pub(super) fn advance(&mut self, step: &Step) {
        match step {
            Step::Create { parent, name, class_of, .. } => {
                let &Class { spatial, canvas, control, container, .. } = class_of;
                self.adopt(parent, vec![Row { path: join_path(parent, name), local: true, spatial, canvas, control, container, base_id: -1, ..Row::default() }]);
            }
            Step::Rename { .. } | Step::Reparent { .. } => {
                let moved = step.moved().expect("it moves");
                for path in &mut self.gone {
                    *path = follow(path, &moved);
                }
                let (mut rows, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.rows).into_iter().partition(|row| matches!(step, Step::Reparent { .. }) && within(&row.path, &moved.0));
                self.rows = kept;
                if let Step::Reparent { node, parent, .. } = step {
                    for row in &mut rows {
                        row.path = follow(&row.path, &moved);
                    }
                    self.count(split_path(node).0, -1);
                    self.adopt(parent, rows);
                } else {
                    for row in &mut self.rows {
                        row.path = follow(&row.path, &moved);
                    }
                }
            }
            Step::Duplicate { .. } => {
                let copies = step.copies();
                // Each parent takes its copies together, after the last node copied.
                let mut done: Vec<&str> = Vec::new();
                for (node, _) in &copies {
                    let parent = split_path(node).0;
                    if done.contains(&parent) {
                        continue;
                    }
                    done.push(parent);
                    let group: Vec<_> = copies.iter().filter(|(node, _)| split_path(node).0 == parent).collect();
                    let copied: Vec<Row> = group
                        .iter()
                        .flat_map(|moved| self.rows.iter().filter(|row| within(&row.path, &moved.0)).map(|row| Row { path: follow(&row.path, moved), base_id: -1, ..row.clone() }))
                        .collect();
                    let last = &group.last().expect("a node to copy").0;
                    let at = self.rows.iter().rposition(|row| within(&row.path, last)).map_or(self.rows.len(), |last| last + 1);
                    self.rows.splice(at..at, copied);
                    self.count(parent, group.len() as isize);
                }
            }
            Step::Delete { nodes, .. } => {
                self.rows.retain(|row| !step.removes(&row.path));
                for node in nodes {
                    self.count(split_path(node).0, -1);
                }
                self.gone.extend(nodes.iter().cloned());
            }
            Step::Set { .. } | Step::Resource { .. } | Step::Transform { .. } | Step::Nothing { .. } => {}
        }
    }
}

/// The names given `as`, and where their nodes are, or nothing once they are deleted.
#[derive(Default)]
struct Labels(HashMap<String, Option<String>>);

impl Labels {
    fn path(&self, target: &str) -> Result<String, String> {
        let Some(named) = target.strip_prefix('@') else { return Ok(target.to_owned()) };
        let (label, rest) = named.split_once('/').map_or((named, None), |(label, rest)| (label, Some(rest)));
        let node = self.0.get(label).ok_or_else(|| format!("Aucune action d’avant ne crée @{label}."))?;
        let node = node.as_ref().ok_or_else(|| format!("@{label} n’est plus dans la scène : une action d’avant l’a supprimé."))?;
        Ok(rest.map_or_else(|| node.clone(), |rest| join_path(node, rest)))
    }

    fn add(&mut self, label: &str, path: &str) -> Result<(), String> {
        if label.is_empty() || label.contains(['@', '/']) {
            return Err(format!("« {label} » ne convient pas à une étiquette : elle ne contient ni @ ni /."));
        }
        if self.0.insert(label.to_owned(), Some(path.to_owned())).is_some() {
            return Err(format!("@{label} désigne déjà un nœud créé avant."));
        }
        Ok(())
    }

    /// A node in a value is `{"node": PATH}`, at any depth.
    fn value(&self, value: &Value) -> Result<Value, String> {
        Ok(match value {
            Value::Array(items) => Value::Array(items.iter().map(|item| self.value(item)).collect::<Result<_, _>>()?),
            Value::Object(fields) => match (fields.len(), fields.get("node").and_then(Value::as_str)) {
                (1, Some(path)) => serde_json::json!({ "node": self.path(path)? }),
                _ => Value::Object(fields.iter().map(|(key, value)| Ok((key.clone(), self.value(value)?))).collect::<Result<_, String>>()?),
            },
            value => value.clone(),
        })
    }
}

/// The steps of these actions on this tree, or the first one that is wrong.
pub(super) fn resolve(actions: &[Action], mut tree: Tree, class_of: &dyn Fn(&str) -> Result<Class, String>) -> Result<Vec<Step>, Refusal> {
    let mut labels = Labels::default();
    let mut steps = Vec::new();
    for (index, action) in actions.iter().enumerate() {
        let step = step(action, &tree, &mut labels, class_of).map_err(|reason| Refusal { index, name: action.name().into(), reason })?;
        tree.advance(&step);
        if let Some(moved) = step.moved() {
            for path in labels.0.values_mut().flatten() {
                *path = follow(path, &moved);
            }
        }
        for path in labels.0.values_mut() {
            path.take_if(|path| step.removes(path));
        }
        steps.push(step);
    }
    Ok(steps)
}

fn step(action: &Action, tree: &Tree, labels: &mut Labels, class_of: &dyn Fn(&str) -> Result<Class, String>) -> Result<Step, String> {
    match action {
        Action::Create { class, parent, name, label } => {
            let parent = labels.path(parent)?;
            let found = class_of(class)?;
            if !tree.row(&parent)?.local && tree.base_ids().is_none() {
                return Err("Ce nœud vient d’une autre scène : ouvrez-la pour lui ajouter un enfant.".into());
            }
            let name = tree.free(&parent, name.as_deref().map_or(Ok(class.as_str()), checked_name)?, None);
            if let Some(label) = label {
                labels.add(label, &join_path(&parent, &name))?;
            }
            let (script, uid) = found.script.clone().unwrap_or_default();
            Ok(Step::Create { parent, name, asked: class.clone(), class: found.native.clone(), script, uid, class_of: found })
        }
        Action::Rename { node, name } => {
            let node = labels.path(node)?;
            let asked = checked_name(name)?;
            if node == "." {
                return Err("La racine de la scène est en lecture seule pour cette action.".into());
            }
            tree.row(&node)?;
            let (parent, old) = split_path(&node);
            let name = tree.free(parent, asked, Some(old));
            Ok(if name == old { Step::Nothing { node } } else { Step::Rename { node, name, asked: asked.to_owned() } })
        }
        Action::Reparent { node, parent } => {
            let (node, parent) = (labels.path(node)?, labels.path(parent)?);
            if node == "." {
                return Err("La racine de la scène ne peut pas être déplacée.".into());
            }
            if within(&parent, &node) {
                return Err("Un nœud ne peut pas être déposé sur lui-même ou sur un de ses enfants.".into());
            }
            tree.row(&parent)?;
            let row = tree.row(&node)?;
            if !row.local || !row.spatial {
                return Err("Seuls les nœuds 3D locaux peuvent être déplacés.".into());
            }
            let (old, name) = split_path(&node);
            if old == parent {
                return Ok(Step::Nothing { node });
            }
            let name = tree.free(&parent, name, None);
            Ok(Step::Reparent { node, parent, name })
        }
        Action::SetProperty { node, property, value } => {
            let node = labels.path(node)?;
            if tree.row(&node)?.spatial && matches!(property.as_str(), "position" | "rotation" | "rotation_degrees" | "scale" | "transform" | "basis" | "quaternion") {
                return Err("La pose d’un nœud 3D se règle avec l’action transform.".into());
            }
            // The 2D view keeps the rectangle in place: see `canvas_anchor`.
            if tree.rows[0].canvas && matches!(property.as_str(), "anchor_left" | "anchor_top" | "anchor_right" | "anchor_bottom") {
                return Err("Une ancre change aussi les marges : réglez-la dans l’inspecteur ou dans la vue 2D.".into());
            }
            let property = property.clone();
            Ok(match resource(value)? {
                Some((new, file)) => Step::Resource { node, property, new, file },
                None => Step::Set { node, property, value: labels.value(value)? },
            })
        }
        Action::Transform { node, position, rotation, scale } => {
            let node = labels.path(node)?;
            let row = tree.row(&node)?;
            if !row.spatial && !row.canvas {
                return Err(format!("{} n’a pas de pose : ce n’est ni un nœud 3D, ni un nœud 2D.", tree.told(&node)));
            }
            let mut parts = Vec::new();
            for (component, value) in Component::ALL.into_iter().zip([position, rotation, scale]) {
                if let Some(asked) = value {
                    parts.push(Part { component, value: pose_value(component, asked, row.spatial)?, asked: asked.clone() });
                }
            }
            if parts.is_empty() {
                return Err("Dites la position, la rotation ou l’échelle.".into());
            }
            Ok(Step::Transform { node, parts })
        }
        Action::Duplicate { nodes, labels: given } => {
            let asked = nodes.iter().map(|node| labels.path(node)).collect::<Result<Vec<_>, _>>()?;
            let nodes = tree.own(&asked)?;
            let mut names: Vec<String> = Vec::new();
            for (index, node) in nodes.iter().enumerate() {
                let (parent, name) = split_path(node);
                let taken = |name: &str| tree.row(&join_path(parent, name)).is_ok() || nodes[..index].iter().zip(&names).any(|(other, given)| split_path(other).0 == parent && given == name);
                let name = free_name(name, taken);
                names.push(name);
            }
            let step = Step::Duplicate { nodes, names, asked: asked.clone() };
            if let Some(given) = given {
                if given.len() != asked.len() {
                    return Err(format!("Il faut une étiquette par nœud : {} pour {}.", given.len(), asked.len()));
                }
                for (label, node) in given.iter().zip(&asked) {
                    // A node inside another one is copied with it.
                    let copies = step.copies();
                    let copy = copies.iter().find(|(from, _)| within(node, from)).expect("each node is copied");
                    labels.add(label, &follow(node, copy))?;
                }
            }
            Ok(step)
        }
        Action::Delete { nodes } => {
            let asked = nodes.iter().map(|node| labels.path(node)).collect::<Result<Vec<_>, _>>()?;
            Ok(Step::Delete { nodes: tree.own(&asked)?, asked })
        }
    }
}

/// The class of a new resource, or a file, or neither when the slot goes empty.
type Given = (Option<String>, Option<String>);

/// What a value puts in a resource slot, or nothing for a value of any other kind.
fn resource(value: &Value) -> Result<Option<Given>, String> {
    let Value::Object(fields) = value else { return Ok(value.is_null().then_some((None, None))) };
    let (new, file) = (fields.get("new"), fields.get("file"));
    match (new.or(file).map(Value::as_str), fields.len()) {
        (None, _) => Ok(None),
        (Some(Some(said)), 1) if !said.is_empty() => Ok(Some((new.map(|_| said.to_owned()), file.map(|_| said.to_owned())))),
        _ => Err("Une ressource est {\"new\": CLASSE} ou {\"file\": \"res://…\"}, sans rien d’autre.".into()),
    }
}

/// What Godot takes for a position, a rotation or a scale said in an action.
fn pose_value(component: Component, asked: &Value, spatial: bool) -> Result<Value, String> {
    let wrong = |wanted: &str| format!("{} : il faut {wanted}.", component.label());
    if !spatial && component == Component::Rotation {
        // As the inspector does with the angle typed in it.
        return asked.as_f64().map(|angle| angle.to_radians().into()).ok_or_else(|| wrong("un nombre, en degrés"));
    }
    let count = if spatial { 3 } else { 2 };
    let numbers = asked.as_array().filter(|items| items.len() == count && items.iter().all(Value::is_number));
    numbers.map(|_| asked.clone()).ok_or_else(|| wrong(if spatial { "trois nombres" } else { "deux nombres" }))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::json;

    /// Monde / Maison / Lampe, Mur, then Jardin.
    pub(in crate::actions) fn tree() -> Tree {
        let row = |path: &str, child_count| Row { path: path.into(), local: true, spatial: true, child_count, base_id: -1, ..Row::default() };
        Tree { rows: vec![row(".", 2), row("Maison", 2), row("Maison/Lampe", 0), row("Maison/Mur", 0), row("Jardin", 0)], root: "Monde".into(), gone: Vec::new() }
    }

    pub(in crate::actions) fn class_of(name: &str) -> Result<Class, String> {
        match name {
            "Node3D" | "OmniLight3D" => Ok(Class { native: name.into(), spatial: true, ..Class::default() }),
            "Heros" => Ok(Class { native: "Node3D".into(), script: Some(("res://heros.gd".into(), "uid://heros".into())), spatial: true, ..Class::default() }),
            _ => Err("Choisissez une classe.".into()),
        }
    }

    pub(in crate::actions) fn actions(value: Value) -> Vec<Action> {
        super::super::read(&value.to_string()).unwrap()
    }

    fn steps(value: Value) -> Result<Vec<Step>, Refusal> {
        resolve(&actions(value), tree(), &class_of)
    }

    #[test]
    fn a_person_reads_the_name_of_the_root() {
        let mut tree = tree();
        assert_eq!(["Maison/Mur", "."].map(|path| tree.told(path).into_owned()), ["Maison/Mur", "Monde"]);
        tree.rows[0].spatial = false;
        let refused = resolve(&actions(json!([{"action": "transform", "node": ".", "position": [1, 0, 0]}])), tree.clone(), &class_of).unwrap_err();
        assert!(refused.reason.starts_with("Monde n’a pas de pose"), "{refused}");
        // Nothing tells its child of the same name apart otherwise.
        tree.rows[1].path = "Monde".into();
        assert_eq!([".", "Monde"].map(|path| tree.told(path).into_owned()), ["Monde (racine)", "Monde"]);
    }

    #[test]
    fn a_label_follows_its_node_when_it_or_its_parent_moves() {
        let steps = steps(json!([
            {"action": "create", "class": "Node3D", "parent": "Maison", "as": "a"},
            {"action": "create", "class": "OmniLight3D", "parent": "@a", "name": "Phare", "as": "b"},
            {"action": "rename", "node": "Maison", "name": "Villa"},
            {"action": "reparent", "node": "@a", "parent": "Jardin"},
            {"action": "set_property", "node": "@a/Phare", "property": "cible", "value": [{"node": "@b"}, {"node": "Villa/Mur"}]},
        ]))
        .unwrap();
        assert_eq!(steps[3], Step::Reparent { node: "Villa/Node3D".into(), parent: "Jardin".into(), name: "Node3D".into() });
        let value = json!([{"node": "Jardin/Node3D/Phare"}, {"node": "Villa/Mur"}]);
        assert_eq!(steps[4], Step::Set { node: "Jardin/Node3D/Phare".into(), property: "cible".into(), value });
    }

    #[test]
    fn a_resource_is_new_or_a_file_or_nothing() {
        let give = |value: Value| {
            let step = steps(json!([{"action": "set_property", "node": "Maison/Mur", "property": "mesh", "value": value}])).unwrap().remove(0);
            assert!(step.asks_godot());
            serde_json::to_value(step).unwrap()
        };
        assert_eq!(give(json!({"new": "BoxMesh"})), json!({"op": "resource", "node": "Maison/Mur", "property": "mesh", "new": "BoxMesh"}));
        assert_eq!(give(json!({"file": "res://mur.tres"})), json!({"op": "resource", "node": "Maison/Mur", "property": "mesh", "file": "res://mur.tres"}));
        assert_eq!(give(Value::Null), json!({"op": "resource", "node": "Maison/Mur", "property": "mesh"}));
        assert_eq!(give(json!({"node": "Jardin"}))["op"], "set");
    }

    #[test]
    fn a_name_already_taken_is_numbered_where_the_node_goes() {
        let steps = steps(json!([
            {"action": "create", "class": "Node3D", "parent": "Jardin", "name": "Lampe"},
            {"action": "reparent", "node": "Maison/Lampe", "parent": "Jardin"},
            {"action": "rename", "node": "Maison/Mur", "name": "Mur"},
            {"action": "create", "class": "Node3D", "parent": "Jardin", "name": "Lampe"},
        ]))
        .unwrap();
        let names: Vec<_> = steps.iter().map(|step| serde_json::to_value(step).unwrap()["name"].clone()).collect();
        assert_eq!(names, [json!("Lampe"), json!("Lampe2"), Value::Null, json!("Lampe3")]);
    }

    #[test]
    fn the_tree_stays_in_the_order_of_godot() {
        let mut tree = tree();
        for step in steps(json!([
            {"action": "create", "class": "Node3D", "parent": "Maison/Lampe", "name": "A"},
            {"action": "reparent", "node": "Maison/Lampe", "parent": "Jardin"},
            {"action": "create", "class": "Node3D", "parent": "Maison", "name": "B"},
        ]))
        .unwrap()
        {
            tree.advance(&step);
        }
        assert_eq!(tree.paths(), [".", "Maison", "Maison/Mur", "Maison/B", "Jardin", "Jardin/Lampe", "Jardin/Lampe/A"]);
        assert_eq!(["Maison", "Jardin", "Jardin/Lampe"].map(|path| tree.row(path).unwrap().child_count), [2, 1, 1]);
    }

    #[test]
    fn says_which_action_is_wrong_and_why() {
        let first = json!({"action": "rename", "node": "Maison", "name": "Villa"});
        for (wrong, reason) in [
            (json!({"action": "rename", "node": "Maison", "name": "A"}), "Aucun nœud Maison dans la scène."),
            (json!({"action": "rename", "node": "Villa", "name": "A/B"}), "Nom de nœud invalide"),
            (json!({"action": "rename", "node": ".", "name": "A"}), "La racine"),
            (json!({"action": "create", "class": "Nod", "parent": "."}), "Choisissez une classe."),
            (json!({"action": "create", "class": "Node3D", "parent": "@a"}), "Aucune action d’avant ne crée @a."),
            (json!({"action": "create", "class": "Node3D", "parent": ".", "name": "A:B"}), "Nom de nœud invalide"),
            (json!({"action": "create", "class": "Node3D", "parent": ".", "as": "a/b"}), "« a/b »"),
            (json!({"action": "reparent", "node": "Villa", "parent": "Villa/Mur"}), "Un nœud ne peut pas"),
            (json!({"action": "set_property", "node": "Ici", "property": "a", "value": 1}), "Aucun nœud Ici"),
        ] {
            let refusal = steps(json!([first, wrong])).unwrap_err();
            assert_eq!((refusal.index, refusal.name.as_str()), (1, wrong["action"].as_str().unwrap()));
            assert!(refusal.reason.starts_with(reason), "{refusal}");
        }
        for (wrong, reason) in [
            (json!({"action": "delete", "nodes": []}), "Dites au moins un nœud."),
            (json!({"action": "delete", "nodes": ["Jardin", "."]}), "La racine"),
            (json!({"action": "duplicate", "nodes": ["."]}), "La racine"),
            (json!({"action": "duplicate", "nodes": ["Jardin", "Jardin"]}), "Jardin est dit deux fois."),
            (json!({"action": "duplicate", "nodes": ["Villa", "Jardin"], "as": ["a"]}), "Il faut une étiquette par nœud : 1 pour 2."),
            (json!({"action": "transform", "node": "Villa"}), "Dites la position"),
            (json!({"action": "transform", "node": "Villa", "position": [1, 2]}), "Position : il faut trois nombres."),
            (json!({"action": "transform", "node": "Villa", "scale": [1, 2, "3"]}), "Échelle : il faut trois nombres."),
            (json!({"action": "transform", "node": "Villa", "rotation": 90}), "Rotation : il faut trois nombres."),
            (json!({"action": "set_property", "node": "Villa", "property": "position", "value": [1, 2, 3]}), "La pose d’un nœud 3D"),
            (json!({"action": "set_property", "node": "Villa", "property": "mesh", "value": {"new": "BoxMesh", "size": [1, 2, 3]}}), "Une ressource est"),
            (json!({"action": "set_property", "node": "Villa", "property": "mesh", "value": {"new": "BoxMesh", "file": "res://a.tres"}}), "Une ressource est"),
            (json!({"action": "set_property", "node": "Villa", "property": "mesh", "value": {"new": 3}}), "Une ressource est"),
            (json!({"action": "set_property", "node": "Villa", "property": "mesh", "value": {"file": ""}}), "Une ressource est"),
        ] {
            let refusal = steps(json!([first, wrong])).unwrap_err();
            assert!(refusal.index == 1 && refusal.reason.starts_with(reason), "{refusal}");
        }
        let twice = json!({"action": "create", "class": "Node3D", "parent": ".", "as": "a"});
        assert!(steps(json!([twice, twice])).unwrap_err().reason.starts_with("@a désigne déjà"));
    }

    #[test]
    fn a_deleted_node_is_gone_for_the_next_actions_with_its_children_and_its_labels() {
        let delete = json!({"action": "delete", "nodes": ["Maison"]});
        for (next, reason) in [
            (json!({"action": "rename", "node": "Maison/Lampe", "name": "A"}), "Maison/Lampe n’est plus dans la scène : une action d’avant l’a supprimé."),
            (json!({"action": "reparent", "node": "@a", "parent": "Jardin"}), "@a n’est plus dans la scène"),
            (json!({"action": "create", "class": "Node3D", "parent": "@a/B"}), "@a n’est plus dans la scène"),
        ] {
            let create = json!({"action": "create", "class": "Node3D", "parent": "Maison", "as": "a"});
            let refusal = steps(json!([create, delete, next])).unwrap_err();
            assert_eq!((refusal.index, refusal.name.as_str()), (2, next["action"].as_str().unwrap()));
            assert!(refusal.reason.starts_with(reason), "{refusal}");
        }
        // Another node may take the place: the label does not go to it.
        let again = json!({"action": "create", "class": "Node3D", "parent": ".", "name": "Maison"});
        assert!(steps(json!([delete, again, {"action": "rename", "node": "Maison", "name": "A"}])).is_ok());
        // Its parent took another name: the reason stays.
        let inside = json!([{"action": "delete", "nodes": ["Maison/Mur"]}, {"action": "rename", "node": "Maison", "name": "Villa"}, {"action": "delete", "nodes": ["Villa/Mur"]}]);
        assert!(steps(inside).unwrap_err().reason.contains("l’a supprimé"));
    }

    #[test]
    fn copies_take_their_names_and_their_place_together() {
        let list = json!([
            {"action": "duplicate", "nodes": ["Maison/Mur", "Maison", "Jardin"], "as": ["mur", "maison", "jardin"]},
            {"action": "duplicate", "nodes": ["Maison/Mur", "Maison/Lampe"], "as": ["b", "a"]},
            {"action": "rename", "node": "@mur", "name": "Porte"},
            {"action": "delete", "nodes": ["Maison/Lampe"]},
        ]);
        let steps = steps(list).unwrap();
        assert_eq!(steps[0].copies(), [("Maison", "Maison2"), ("Jardin", "Jardin2")].map(|(from, to)| (from.to_owned(), to.to_owned())));
        assert!(matches!(&steps[1], Step::Duplicate { nodes, names, .. } if nodes == &["Maison/Lampe", "Maison/Mur"] && names == &["Lampe2", "Mur2"]));
        assert!(matches!(&steps[2], Step::Rename { node, .. } if node == "Maison2/Mur"), "the copy inside the copy of its parent");
        let mut tree = tree();
        for step in &steps {
            tree.advance(step);
        }
        assert_eq!(tree.paths(), [".", "Maison", "Maison/Mur", "Maison/Lampe2", "Maison/Mur2", "Jardin", "Maison2", "Maison2/Lampe", "Maison2/Porte", "Jardin2"]);
        assert_eq!([".", "Maison"].map(|path| tree.row(path).unwrap().child_count), [4, 3]);
    }

    #[test]
    fn nodes_of_another_scene_are_neither_copied_nor_deleted() {
        let mut tree = tree();
        tree.rows[3].local = false;
        for name in ["duplicate", "delete"] {
            let refusal = resolve(&actions(json!([{"action": name, "nodes": ["Maison/Mur"]}])), tree.clone(), &class_of).unwrap_err();
            assert!(refusal.reason.starts_with("Maison/Mur vient d’une autre scène"), "{refusal}");
        }
    }

    #[test]
    fn a_2d_pose_has_two_numbers_and_an_angle_in_degrees() {
        let mut tree = tree();
        for row in &mut tree.rows {
            (row.spatial, row.canvas) = (false, true);
        }
        let ask = |fields: Value| {
            let mut action = json!({"action": "transform", "node": "Jardin"});
            action.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            resolve(&actions(json!([action])), tree.clone(), &class_of)
        };
        let Step::Transform { parts, .. } = &ask(json!({"rotation": 180, "position": [1, 2]})).unwrap()[0] else { panic!("a pose") };
        assert_eq!((&parts[0].value, &parts[1].value), (&json!([1, 2]), &json!(std::f64::consts::PI)));
        assert_eq!(ask(json!({"rotation": [0, 0, 90]})).unwrap_err().reason, "Rotation : il faut un nombre, en degrés.");
        assert_eq!(ask(json!({"position": [0, 0, 0]})).unwrap_err().reason, "Position : il faut deux nombres.");
        tree.rows[4].canvas = false;
        assert!(resolve(&actions(json!([{"action": "transform", "node": "Jardin", "position": [1, 2]}])), tree, &class_of).unwrap_err().reason.contains("n’a pas de pose"));
    }
}
