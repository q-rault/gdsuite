//! Spike, to throw away: edits with their values, by the path of the interface.
//!
//!     node create CLASS [PARENT [NAME]]
//!     node set PATH PROPERTY JSON     {"new": "BoxMesh"} or {"file": "res://…"} for a resource;
//!                                     `mesh:size` for a property inside one
//!     node reparent PATH PARENT
//!     scene save
//!     batch JSON [save]               all or nothing, in one edit. JSON is a list of
//!         {"set": PATH | [PATHS] (* is any name, ** any path), "class": CLASS, "to": {PROPERTY: VALUE}}
//!         {"create": CLASS, "in": PARENT, "name": NAME, "to": {…}}
//!         {"instance": "res://….tscn", "in": PARENT, "name": NAME, "to": {…}}
//!         {"move": PATH, "in": PARENT}
//!     and {"new": "BoxMesh", "size": [2, 1, 2]} is a value too.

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
            ["batch", actions, rest @ ..] => {
                if !matches!(rest, [] | ["save"]) {
                    return Err("batch JSON [save]".into());
                }
                let actions: Vec<Value> = serde_json::from_str(actions).map_err(|error| format!("not a JSON list of actions: {error}"))?;
                self.test.batch = None;
                self.properties.request += 1;
                let request = self.properties.request;
                let scene = format!("res://{}", self.scene);
                self.send_command(&format!("action_batch {}", json!({ "request": request, "scene": scene, "actions": actions }))).map_err(|error| error.to_string())?;
                self.properties.pending_edit = Some(request);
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
        if let Some(answer) = self.test.batch.take() {
            return Ok(answer);
        }
        Ok(json!({ "changed": done, "selection": *self.selected_paths, "dirty": self.document.dirty() }))
    }

    pub(crate) fn on_action_batch(&mut self, message: BatchAnswer, cx: &mut Context<Self>) -> crate::messages::Flow {
        if self.properties.pending_edit != Some(message.request) {
            return crate::messages::Flow::Break(None);
        }
        self.properties.pending_edit = None;
        let result = match message.error {
            Some(error) => Err(format!("nothing was changed. {error}")),
            None => self.plan_batch(message.replies),
        };
        let result = result.and_then(|(text, changes, made)| {
            self.test.batch = Some(json!({ "changes": changes, "created": made }));
            if text == self.document.text() {
                return Ok(());
            }
            self.batch.message = format!("{changes} modifications.");
            self.stage_edit(SceneChange { text, before: self.selected_paths.to_vec(), after: Vec::new(), operation: SceneOperation::Batch, file: None })
        });
        if let Err(error) = result {
            self.test.errors.push(error);
        }
        cx.notify();
        crate::messages::Flow::Continue(())
    }

    /// The text of the scene after all the actions, how many changes, and the nodes created.
    fn plan_batch(&self, replies: Vec<Value>) -> Result<(String, usize, usize), String> {
        fn read<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, String> {
            serde_json::from_value(value.clone()).map_err(|error| format!("{error}: {value}"))
        }
        let ids = |text: &str| -> std::collections::HashSet<String> {
            text.lines().filter(|line| line.starts_with("[sub_resource")).filter_map(|line| Some(line.split_once(" id=\"")?.1.split_once('"')?.0.to_owned())).collect()
        };
        let mut live = self.live_paths();
        let mut text = self.document.text().to_owned();
        let mut marks = std::collections::HashMap::new();
        let (mut changes, mut made) = (0, 0);
        for mut reply in replies {
            let real = reply["resource"].as_str().and_then(|name| marks.get(name)).cloned();
            if let Some(real) = real {
                reply["resource"] = json!(Value::String(real));
            }
            let document = self.document.with_text(text.clone());
            let word = |key: &str| reply[key].as_str().unwrap_or_default().to_owned();
            let path = word("path");
            let planned = match reply["kind"].as_str().unwrap_or_default() {
                "create" => {
                    let kind = NodeKind::Class { class: word("class").leak(), name: word("name").leak(), control: reply["control"] == true };
                    let change = document.create_canvas_node(kind, [0.; 3], &[], &live, &word("parent"), reply["managed"] == true)?;
                    if change.after != [path.clone()] {
                        return Err(format!("{path} would be {:?}", change.after));
                    }
                    live.push(path.clone());
                    made += 1;
                    Some(change.text)
                }
                "instance" => {
                    let file = word("file");
                    let relative = Path::new(file.trim_start_matches("res://"));
                    self.check_scene_saved(relative)?;
                    let source = self.files.read_scene(relative).map_err(|error| error.to_string())?;
                    let change = document.instance_scene(&format!("res://{}", self.scene), &Instanced { resource: &file, text: &source },
                        InstancePlacement::Tree { parent: &word("parent"), name: &word("name") }, &[], &live)?;
                    live.push(path.clone());
                    made += 1;
                    Some(change.text)
                }
                "pose" => {
                    let component = transform::Component::ALL.into_iter().find(|component| component.key() == reply["component"]).ok_or("no such component")?;
                    if reply["before"] == reply["after"] { None } else {
                        Some(document.moved_text(&text, &path, component, read(&reply["before"])?, read(&reply["after"])?).map_err(|error| format!("{path}: {error}"))?)
                    }
                }
                "visible" => document.set_visibility(&path, reply["shown"] == true)?.map(|change| change.text),
                "reparent" => {
                    let message: crate::messages::payload::Reparent = read(&reply)?;
                    let (Some(before), Some(after)) = (message.before, message.after) else { return Err("no pose".into()) };
                    let source = word("source");
                    let change = document.reparent(&source, &word("parent"), &live, before, after, &message.tracks)?;
                    change.map(|change| {
                        for path in &mut live {
                            if let Some(rest) = path.strip_prefix(&source).filter(|rest| rest.is_empty() || rest.starts_with('/')) {
                                *path = format!("{}{rest}", change.after[0]);
                            }
                        }
                        change.text
                    })
                }
                "node_resource_new" => {
                    let message: crate::messages::payload::NodeResourceNew = read(&reply)?;
                    let change = document.new_sub_resource(&path, &message.resource, &message.property, &message.class, &message.order)?;
                    let known = ids(&text);
                    let id = ids(&change.text).into_iter().find(|id| !known.contains(id)).ok_or("the new resource has no id")?;
                    marks.insert(word("mark"), id);
                    Some(change.text)
                }
                "node_resource_file" => {
                    let message: crate::messages::payload::NodeResourceFile = read(&reply)?;
                    let external = document::ExternalFile { kind: &message.kind, uid: &message.uid, path: &message.file };
                    let external = (!message.file.is_empty()).then_some(&external);
                    Some(document.set_resource_file(&path, &message.resource, &message.property, external, message.stored, &message.order)?.text)
                }
                "node_property" => {
                    let message: crate::messages::payload::NodeProperty = read(&reply)?;
                    let change = if !message.changes.is_empty() {
                        document.set_resource_lines(&message.file, &message.resource, &message.changes, &message.order, &[])
                    } else if message.resource.is_empty() {
                        document.set_node_property(&path, &message.property, message.before.as_deref(), message.after.as_deref(), &message.order, message.node_paths.as_deref())
                    } else {
                        document.set_resource_property(&message.resource, &message.property, message.before.as_deref(), message.after.as_deref(), &message.order, &[])
                    };
                    change.map_err(|error| format!("{path}.{}: {error}", message.property))?.map(|change| change.text)
                }
                kind => return Err(format!("no action {kind}")),
            };
            if let Some(next) = planned {
                changes += 1;
                text = next;
            }
        }
        Ok((text, changes, made))
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct BatchAnswer {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    replies: Vec<Value>,
}
