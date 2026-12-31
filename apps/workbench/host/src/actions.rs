//! Spike, to throw away: edits with their values, by the path of the interface.
//!
//!     node create CLASS [PARENT [NAME]]
//!     node set PATH PROPERTY JSON     {"new": "BoxMesh"} or {"file": "res://…"} for a resource;
//!                                     `mesh:size` for a property inside one
//!     node reparent PATH PARENT
//!     scene save

use crate::*;
use serde_json::{Value, json};

/// What an action is compared with once Godot answered.
pub(crate) struct Before {
    place: (usize, usize),
    save: bool,
}

impl Workbench {
    /// Whether Godot was just asked: only the dialog of the interface asks otherwise.
    pub(crate) fn ask_node_classes(&mut self) -> bool {
        !self.node_classes.known() && self.send_command("node_classes {}").is_ok()
    }

    /// The pose of a 3D node is only edited while it is selected, as Godot gives it then: this
    /// selects it, and tells whether to wait for Godot.
    pub(crate) fn select_for_pose(&mut self, words: &[String]) -> bool {
        let [node, set, path, property, _] = words else { return false };
        let pose = node == "node" && set == "set" && ["position", "rotation", "scale"].contains(&property.as_str()) && !self.canvas_scene();
        if !pose || self.busy() || self.dialog_open() || self.selected_paths.as_slice() == [path.clone()] || !self.nodes.iter().any(|row| row.path == *path && row.spatial) {
            return false;
        }
        self.select(path, false);
        true
    }

    /// Something of the interface that waits for the user, whose answer an edit would change.
    fn dialog_open(&self) -> bool {
        self.node_classes.dialog.is_some() || self.external.asked.is_some() || self.tree_tools.renaming.is_some() || self.close_prompt || self.rename_input.is_some() || self.number_input.is_some()
    }

    pub(crate) fn before_action(&mut self, words: &[String]) -> Result<Before, String> {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("busy: a gesture or an edit is under way".into());
        }
        if self.dialog_open() {
            return Err("busy: a dialog or a field is open".into());
        }
        self.status.clear();
        let before = Before { place: self.document.history_place(), save: words[0] == "scene" };
        let known = |path: &str| if self.nodes.iter().any(|row| row.path == path) { Ok(()) } else { Err(format!("no node {path}")) };
        match words.as_slice() {
            ["node", "create", class, rest @ ..] => {
                let parent = rest.first().copied().unwrap_or(".");
                known(parent)?;
                self.new_node_in(class, Some(parent), rest.get(1).copied())?;
            }
            ["node", "set", path, property, value] => {
                known(path)?;
                let property = property.replace(':', "›");
                let value: Value = serde_json::from_str(value).map_err(|error| format!("{value} is not JSON: {error}"))?;
                if let Some(class) = value["new"].as_str() {
                    self.new_node_resource(path, &property, class)?;
                } else if let Some(file) = value["file"].as_str() {
                    self.set_node_resource_file(path, &property, Some(file.to_owned()))?;
                } else if let Some(component) = transform::Component::ALL.into_iter().find(|component| component.key() == property).filter(|_| !self.canvas_scene()) {
                    // The rotation is in degrees, as in the inspector.
                    let value: Axes = serde_json::from_value(value).map_err(|_| "a pose takes three numbers".to_owned())?;
                    if !self.editable(component) {
                        return Err(format!("{property} of {path} cannot be edited here"));
                    }
                    self.set_transform(component, value);
                } else if let ("visible", Some(shown), false) = (property.as_str(), value.as_bool(), self.canvas_scene()) {
                    if let Some(change) = self.document.set_visibility(path, shown)? {
                        self.stage_edit(change)?;
                    }
                } else {
                    self.edit_node_property(path, &property, value)?;
                }
            }
            ["node", "reparent", path, parent] => {
                known(path)?;
                known(parent)?;
                self.drop_scene_node(path, parent)?;
            }
            ["scene", "save"] => {
                if !self.save() {
                    return Err(self.status.clone());
                }
            }
            _ => return Err("node create CLASS [PARENT [NAME]] | node set PATH PROPERTY JSON | node reparent PATH PARENT | scene save".into()),
        }
        Ok(before)
    }

    /// Godot refuses through the status only: the history tells whether the edit was made.
    pub(crate) fn after_action(&mut self, before: Before, settled: bool) -> Result<Value, String> {
        let errors = std::mem::take(&mut self.test.errors);
        if !settled {
            return Err("Godot did not finish in time".into());
        }
        let done = self.document.history_place() != before.place;
        if !errors.is_empty() || !done && !before.save && !self.status.is_empty() {
            return Err(if errors.is_empty() { self.status.clone() } else { errors.join("\n") });
        }
        Ok(json!({ "changed": done, "selection": *self.selected_paths, "dirty": self.document.dirty() }))
    }
}
