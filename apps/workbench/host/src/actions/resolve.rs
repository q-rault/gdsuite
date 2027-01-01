//! First, without Godot: who each action is about, and the names it gives.

use super::{Action, Refusal};
use crate::SceneNode;
use crate::document::{checked_name, free_name, join_path, split_path};
use serde::Serialize;
use serde_json::Value;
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
pub(super) struct Tree(Vec<Row>);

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
    /// The node already has this name, or this parent.
    Nothing { node: String },
}

impl Step {
    /// Whether only Godot can tell what it writes.
    pub(super) fn asks_godot(&self) -> bool {
        matches!(self, Self::Reparent { .. } | Self::Set { .. })
    }

    /// The path that a node leaves, and the one it takes.
    pub(super) fn moved(&self) -> Option<(String, String)> {
        match self {
            Self::Rename { node, name, .. } => Some((node.clone(), join_path(split_path(node).0, name))),
            Self::Reparent { node, parent, name } => Some((node.clone(), join_path(parent, name))),
            _ => None,
        }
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
        Self(nodes.iter().map(row).collect())
    }

    pub(super) fn paths(&self) -> Vec<String> {
        self.0.iter().map(|row| row.path.clone()).collect()
    }

    pub(super) fn row(&self, path: &str) -> Result<&Row, String> {
        self.0.iter().find(|row| row.path == path).ok_or_else(|| format!("Aucun nœud {path} dans la scène."))
    }

    /// The root when this scene inherits another one: its nodes, as they are there.
    pub(super) fn base_ids(&self) -> Option<Vec<i64>> {
        self.0.first().filter(|root| root.inherited)?;
        Some(self.0.iter().filter(|row| row.inherited).map(|row| row.base_id).collect())
    }

    /// The name that a node asked as `wanted` takes under this parent.
    fn free(&self, parent: &str, wanted: &str, own: Option<&str>) -> String {
        free_name(wanted, |name| Some(name) != own && self.row(&join_path(parent, name)).is_ok())
    }

    fn adopt(&mut self, parent: &str, rows: Vec<Row>) {
        let last = self.0.iter().rposition(|row| within(&row.path, parent)).map_or(self.0.len(), |last| last + 1);
        self.0.splice(last..last, rows);
        self.count(parent, 1);
    }

    fn count(&mut self, parent: &str, more: isize) {
        if let Some(row) = self.0.iter_mut().find(|row| row.path == parent) {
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
                let (mut rows, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.0).into_iter().partition(|row| matches!(step, Step::Reparent { .. }) && within(&row.path, &moved.0));
                self.0 = kept;
                if let Step::Reparent { node, parent, .. } = step {
                    for row in &mut rows {
                        row.path = follow(&row.path, &moved);
                    }
                    self.count(split_path(node).0, -1);
                    self.adopt(parent, rows);
                } else {
                    for row in &mut self.0 {
                        row.path = follow(&row.path, &moved);
                    }
                }
            }
            Step::Set { .. } | Step::Nothing { .. } => {}
        }
    }
}

/// The names given `as`, and where their nodes are.
#[derive(Default)]
struct Labels(HashMap<String, String>);

impl Labels {
    fn path(&self, target: &str) -> Result<String, String> {
        let Some(named) = target.strip_prefix('@') else { return Ok(target.to_owned()) };
        let (label, rest) = named.split_once('/').map_or((named, None), |(label, rest)| (label, Some(rest)));
        let node = self.0.get(label).ok_or_else(|| format!("Aucune action d’avant ne crée @{label}."))?;
        Ok(rest.map_or_else(|| node.clone(), |rest| join_path(node, rest)))
    }

    fn add(&mut self, label: &str, path: &str) -> Result<(), String> {
        if label.is_empty() || label.contains(['@', '/']) {
            return Err(format!("« {label} » ne convient pas à une étiquette : elle ne contient ni @ ni /."));
        }
        if self.0.insert(label.to_owned(), path.to_owned()).is_some() {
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
            for path in labels.0.values_mut() {
                *path = follow(path, &moved);
            }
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
            tree.row(&node)?;
            // The 2D view keeps the rectangle in place: see `canvas_anchor`.
            if tree.0[0].canvas && matches!(property.as_str(), "anchor_left" | "anchor_top" | "anchor_right" | "anchor_bottom") {
                return Err("Une ancre change aussi les marges : réglez-la dans l’inspecteur ou dans la vue 2D.".into());
            }
            Ok(Step::Set { node, property: property.clone(), value: labels.value(value)? })
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::json;

    /// Monde / Maison / Lampe, Mur, then Jardin.
    pub(in crate::actions) fn tree() -> Tree {
        let row = |path: &str, child_count| Row { path: path.into(), local: true, spatial: true, child_count, base_id: -1, ..Row::default() };
        Tree(vec![row(".", 2), row("Maison", 2), row("Maison/Lampe", 0), row("Maison/Mur", 0), row("Jardin", 0)])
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
        let twice = json!({"action": "create", "class": "Node3D", "parent": ".", "as": "a"});
        assert!(steps(json!([twice, twice])).unwrap_err().reason.starts_with("@a désigne déjà"));
    }
}
