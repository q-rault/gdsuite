//! The edits of a scene as values: a name, targets and arguments. The interface, a session
//! and an agent make them the same way: [`crate::Workbench::compute`] gives the scene they would
//! leave, without changing anything, then [`crate::Workbench::apply`] does them as one edit.
//! See docs/actions.md. `actions.toml` says which function of the editor each one is.

mod resolve;
mod run;
mod write;

use crate::document::{Document, FileText, TransformChange};
use crate::transform::Pose;
use crate::SceneChange;
use serde::{Deserialize, Serialize};
pub(crate) use resolve::Class;
pub(crate) use run::{Actions, Answer, Focus, Then};

/// One edit. Each target is said: neither the selection nor the active panel counts. A node
/// is a path from the root, `.`, in the scene that the actions before leave, or `@name`, the
/// node that an action before made `as` this name.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Action {
    /// Adds a node of a class of Godot or of the project, the last one under `parent`.
    Create {
        class: String,
        parent: String,
        /// Without it, the class gives its own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// How the next actions call the node.
        #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Rename { node: String, name: String },
    /// The node keeps its place in the world.
    Reparent { node: String, parent: String },
    /// `value` is what the inspector sends: `property` may go on into a resource of the scene, as `mesh›size`.
    /// A resource slot takes `{"new": "BoxMesh"}`, `{"file": "res://…"}`, or null to go empty.
    SetProperty { node: String, property: String, value: serde_json::Value },
    /// Places a node under its parent, as the inspector shows it: three numbers in 3D, two in 2D
    /// and one angle, in degrees. What is not said stays as it is.
    Transform {
        node: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rotation: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<serde_json::Value>,
    },
    /// Copies nodes with their children, each group after its last one, as Godot does.
    Duplicate {
        nodes: Vec<String>,
        /// How the next actions call each copy, in the order of `nodes`.
        #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
        labels: Option<Vec<String>>,
    },
    /// Takes nodes away with their children, and what connects or names them.
    Delete { nodes: Vec<String> },
}

impl Action {
    /// Its name in JSON.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Create { .. } => "create",
            Self::Rename { .. } => "rename",
            Self::Reparent { .. } => "reparent",
            Self::SetProperty { .. } => "set_property",
            Self::Transform { .. } => "transform",
            Self::Duplicate { .. } => "duplicate",
            Self::Delete { .. } => "delete",
        }
    }
}

/// Reads a list of actions. An error says which one is wrong.
pub(crate) fn read(text: &str) -> Result<Vec<Action>, String> {
    let list: Vec<serde_json::Value> = serde_json::from_str(text).map_err(|error| format!("Il faut une liste d’actions en JSON. {error}"))?;
    let mut actions = Vec::new();
    for (index, value) in list.into_iter().enumerate() {
        let name = value["action"].as_str().unwrap_or("sans nom").to_owned();
        actions.push(serde_json::from_value(value).map_err(|error| Refusal { index, name, reason: error.to_string() }.to_string())?);
    }
    Ok(actions)
}

/// Why a list of actions cannot be done. Nothing changed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Refusal {
    /// From 0.
    pub(crate) index: usize,
    /// The name of the action, as in JSON.
    pub(crate) name: String,
    pub(crate) reason: String,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Action {} ({}) : {}", self.index + 1, self.name, self.reason)
    }
}

/// What one action does, for a person to read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Change {
    /// The index of the action, from 0.
    pub(crate) action: usize,
    pub(crate) text: String,
    /// Whether the scene, or a resource file, is another one after it.
    pub(crate) changes: bool,
}

/// What a list of actions would do, computed without doing it.
pub(crate) struct Plan {
    /// The scene it was computed on, and its text.
    scene: String,
    base: String,
    /// The resource files with edits at that time.
    files: Vec<FileText>,
    change: SceneChange,
    /// The nodes that take another path, one after the other, each with the scene it leaves.
    moves: Vec<Move>,
    /// What the history says of several actions. One alone keeps its own words.
    pub(crate) label: Option<String>,
    /// Where the only node that moves must still be.
    pub(crate) world: Option<Pose>,
    /// The only 3D node that a gesture places: Godot shows it without loading the scene again.
    placed: Option<TransformChange>,
    pub(crate) changes: Vec<Change>,
    /// The paths of the nodes created, copies included, in the scene that results.
    pub(crate) created: Vec<String>,
}

/// A node that leaves a path for another one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Move {
    pub(crate) from: String,
    pub(crate) to: String,
    /// The scene just before.
    pub(crate) scene: String,
}

impl Plan {
    /// The scene that results.
    pub(crate) fn text(&self) -> &str {
        &self.change.text
    }

    /// The resource file that results, when the actions change one.
    pub(crate) fn file(&self) -> Option<&FileText> {
        self.change.file.as_ref()
    }

    /// Whether the actions leave everything as it is.
    pub(crate) fn is_empty(&self) -> bool {
        !self.changes.iter().any(|change| change.changes)
    }

    /// Whether the scene is still the one it was computed on.
    pub(crate) fn check(&self, scene: &str, document: &Document) -> Result<(), String> {
        if self.scene != scene || self.base != document.text() || self.files != document.files() {
            return Err("La scène a changé depuis le calcul de ces actions : calculez-les à nouveau.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// One of each, with all its arguments: the compiler asks for the next one here.
    fn every_action() -> Vec<Action> {
        let all = vec![
            Action::Create { class: "Node3D".into(), parent: ".".into(), name: Some("A".into()), label: Some("a".into()) },
            Action::Rename { node: "@a".into(), name: "B".into() },
            Action::Reparent { node: "@a".into(), parent: "C".into() },
            Action::SetProperty { node: "@a".into(), property: "visible".into(), value: false.into() },
            Action::Transform { node: "@a".into(), position: Some(serde_json::json!([1, 2, 3])), rotation: Some(serde_json::json!([0, 90, 0])), scale: Some(serde_json::json!([1, 1, 2])) },
            Action::Duplicate { nodes: vec!["@a".into()], labels: Some(vec!["b".into()]) },
            Action::Delete { nodes: vec!["@a".into()] },
        ];
        for action in &all {
            match action {
                Action::Create { .. } | Action::Rename { .. } | Action::Reparent { .. } | Action::SetProperty { .. } => {}
                Action::Transform { .. } | Action::Duplicate { .. } | Action::Delete { .. } => {}
            }
        }
        all
    }

    #[test]
    fn the_registry_has_each_action_with_its_arguments() {
        #[derive(Deserialize)]
        struct Line {
            action: Option<String>,
            #[serde(default)]
            args: BTreeMap<String, String>,
        }
        let registry: BTreeMap<String, Vec<Line>> = toml::from_str(include_str!("../actions.toml")).expect("actions.toml");
        let listed: BTreeMap<String, BTreeSet<String>> =
            registry.into_values().flatten().filter_map(|line| Some((line.action?, line.args.into_keys().collect()))).collect();
        let ours = every_action().into_iter().map(|action| {
            let serde_json::Value::Object(mut fields) = serde_json::to_value(&action).unwrap() else { panic!("{action:?}") };
            assert_eq!(fields.remove("action").unwrap(), action.name());
            (action.name().to_owned(), fields.into_iter().map(|(name, _)| name).collect())
        });
        assert_eq!(listed, ours.collect());
    }

    #[test]
    fn reads_what_it_writes_and_says_which_action_is_wrong() {
        let text = serde_json::to_string(&every_action()).unwrap();
        assert_eq!(read(&text).unwrap(), every_action());
        for (wrong, part) in [
            (r#"[{"action": "rename", "node": "A", "name": "B"}, {"action": "rename", "node": "A"}]"#, "Action 2 (rename) : missing field `name`"),
            (r#"[{"action": "rename", "node": "A", "name": "B", "nom": "C"}]"#, "Action 1 (rename) : unknown field `nom`"),
            // `null` empties a slot: it has to be said.
            (r#"[{"action": "set_property", "node": "A", "property": "mesh"}]"#, "Action 1 (set_property) : missing field `value`"),
            (r#"[{"action": "fly"}]"#, "Action 1 (fly) : unknown variant `fly`"),
            (r#"[3]"#, "Action 1 (sans nom)"),
            (r#"{"action": "rename"}"#, "Il faut une liste"),
        ] {
            let error = read(wrong).unwrap_err();
            assert!(error.starts_with(part), "{error}");
        }
    }
}
