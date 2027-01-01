//! The generic part of the inspector: every editor property Godot lists for
//! the selected node, grouped by class. Godot converts and checks each new
//! value and answers with the scene line before and after the edit.

use crate::actions::{Action, Focus, Plan};
use crate::animation::calls::{LISTED, named};
use crate::fit::Fit;
use crate::inspector::{InputTarget, NumberInput};
use crate::{audio, export, import};
use crate::project::{PREFIX, SETTINGS};
use crate::{Workbench, theme};
use crate::system::PathText as _;
use gpui::{Context, Div, MouseButton, Pixels, Point, div, prelude::*, px, rgb};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// A longer list of classes has a filter.
const FILTERED: usize = 10;

/// The Transform group of the Godot interface, once closed.
const TRANSFORM_CLOSED: &str = "Node3D›Transform closed";

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EnumOption {
    pub label: String,
    pub value: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct NodeProperty {
    pub name: String,
    pub label: String,
    /// The inspector group inside the class, such as "Visibility Range".
    #[serde(default)]
    pub group: String,
    /// bool, int, float, enum, string, nodepath, vector2, vector3, vector4, color, resource, array or other.
    pub kind: String,
    #[serde(default)]
    pub value: serde_json::Value,
    /// A read-only summary for values without a field.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub options: Vec<EnumOption>,
    #[serde(default)]
    pub editable: bool,
    /// A resource saved inside the scene, which opens in place.
    #[serde(default)]
    pub embedded: bool,
    /// The classes an empty resource slot can create.
    #[serde(default)]
    pub choices: Vec<String>,
    /// The properties of an open embedded resource, named through it: material_override›albedo_color.
    /// An open array lists its size, waypoints›#size, then its elements, waypoints›0.
    #[serde(default)]
    pub children: Vec<NodeProperty>,
    /// An element of an array or an entry of a dictionary, which can go.
    #[serde(default)]
    pub removable: bool,
    /// An element of an array that can move up.
    #[serde(default)]
    pub movable: bool,
    /// A resource slot that takes a file of the project, and can be emptied.
    #[serde(default)]
    pub droppable: bool,
    /// The scene id of an embedded resource, which several properties may share.
    #[serde(default)]
    pub resource_id: String,
    /// A resource file of the project, res://….tres, which opens in place too:
    /// its edits go to that file.
    #[serde(default)]
    pub file: String,
    /// The shader file in this slot, which opens in the Script panel.
    #[serde(default)]
    pub script: String,
    /// The type a new shader starts with, for a material's `shader`.
    #[serde(default)]
    pub shader_type: String,
    /// A setting of the project that Godot shows among the advanced ones.
    #[serde(default)]
    pub advanced: bool,
    /// The points of an open gradient or curve.
    #[serde(default)]
    pub ramp: Option<crate::ramps::Ramp>,
    /// The kind of layers this number holds, such as `3d_physics`.
    #[serde(default)]
    pub layers: String,
    /// How the pointer drags a number.
    #[serde(default)]
    pub range: Option<NumberRange>,
    /// A color without transparency.
    #[serde(default)]
    pub opaque: bool,
    /// The value that goes back to the default, when this one differs.
    #[serde(default)]
    pub revert: Option<serde_json::Value>,
}

/// The bounds of a number and the speed of its drag, as `number_range.gd` reads them.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct NumberRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// A value may go under `min`, or over `max`.
    pub less: bool,
    pub greater: bool,
    /// The field shows how far the value is between the bounds.
    pub slider: bool,
    /// The change per pixel of a field without a slider.
    pub pixel: f64,
    /// The property holds radians, and Godot shows degrees.
    #[serde(default)]
    pub degrees: bool,
}

impl NumberRange {
    pub fn clamp(&self, value: f64) -> f64 {
        let value = if self.less { value } else { value.max(self.min) };
        if self.greater { value } else { value.min(self.max.max(self.min)) }
    }
}

/// The rows of a class section with their depth, open resources included.
pub(crate) fn flatten<'a>(
    properties: &'a [NodeProperty],
    depth: usize,
    expanded: &HashSet<String>,
    ramps: &crate::ramps::Ramps,
    rows: &mut Vec<(usize, &'a NodeProperty)>,
) {
    for property in properties {
        if !ramps.shows(&property.name) {
            continue;
        }
        rows.push((depth, property));
        if property.opens() && expanded.contains(&property.name) {
            flatten(&property.children, depth + 1, expanded, ramps, rows);
        }
    }
}

impl NodeProperty {
    /// An embedded resource, a resource file, an array or a dictionary, which opens in place.
    pub fn opens(&self) -> bool {
        self.embedded || !self.file.is_empty() || matches!(self.kind.as_str(), "array" | "dictionary")
    }

    pub fn number(&self) -> Option<f64> {
        self.value.as_f64()
    }

    pub fn components(&self) -> Vec<f64> {
        self.value
            .as_array()
            .map(|items| items.iter().filter_map(serde_json::Value::as_f64).collect())
            .unwrap_or_default()
    }

    fn in_degrees(&self) -> bool {
        self.range.as_ref().is_some_and(|range| range.degrees)
    }

    /// A number of this property as its field shows it: an angle is in degrees.
    pub fn typed(&self, value: f64) -> String {
        if self.in_degrees() { format!("{}°", short(value.to_degrees())) } else { short(value) }
    }

    /// The value as the inspector shows it.
    pub fn display(&self) -> String {
        match self.kind.as_str() {
            "bool" => if self.value.as_bool() == Some(true) { "Oui" } else { "Non" }.into(),
            "int" => self.value.as_i64().map(|value| value.to_string()).unwrap_or_default(),
            "float" => self.number().map(|value| self.typed(value)).unwrap_or_default(),
            "enum" => {
                let value = self.value.as_i64();
                self.options
                    .iter()
                    .find(|option| Some(option.value) == value)
                    .map(|option| option.label.clone())
                    .unwrap_or_else(|| value.map(|value| value.to_string()).unwrap_or_default())
            }
            "string" | "nodepath" => self.value.as_str().unwrap_or_default().to_owned(),
            "color" => hex(&self.components()),
            "vector2" | "vector3" | "vector4" | "rect2" => self.components().into_iter().map(|value| self.typed(value)).collect::<Vec<_>>().join(" ; "),
            _ => self.text.clone(),
        }
    }

    /// The JSON value Godot receives once a field is typed in.
    pub fn parse(&self, component: usize, input: &str) -> Result<serde_json::Value, String> {
        let number = || -> Result<f64, String> {
            let value = crate::numbers::evaluate(input).ok_or("Entrez une valeur numérique valide.".to_owned())?;
            let value = if self.in_degrees() { value.to_radians() } else { value };
            Ok(self.range.as_ref().map_or(value, |range| range.clamp(value)))
        };
        match self.kind.as_str() {
            "int" => Ok(serde_json::json!(number()?.round() as i64)),
            "float" => Ok(serde_json::json!(number()?)),
            "string" => Ok(serde_json::json!(input)),
            "nodepath" => Ok(serde_json::json!(input.trim())),
            "vector2" | "vector3" | "vector4" | "rect2" => {
                let mut values = self.components();
                *values.get_mut(component).ok_or("Ce champ n’existe pas.")? = number()?;
                Ok(serde_json::json!(values))
            }
            "color" => {
                let digits = input.trim().trim_start_matches('#');
                if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err("Entrez une couleur #RRGGBB ou #RRGGBBAA.".into());
                }
                let color = u32::from_str_radix(&digits[..6], 16).map_err(|error| error.to_string())?;
                // Without its own digits, the transparency stays.
                let alpha = match u8::from_str_radix(&digits[6..], 16) {
                    Ok(alpha) if !self.opaque => f64::from(alpha) / 255.,
                    _ => self.components().get(3).copied().unwrap_or(1.),
                };
                let channel = |shift: u32| f64::from((color >> shift) & 255) / 255.;
                Ok(serde_json::json!([channel(16), channel(8), channel(0), alpha]))
            }
            _ => Err("Cette propriété ne se modifie pas ici.".into()),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PropertyGroup {
    pub name: String,
    /// The exported variables of the node's script, after its classes.
    #[serde(default)]
    pub script: bool,
    pub properties: Vec<NodeProperty>,
}

#[derive(Default)]
pub struct Properties {
    /// The node Godot listed, and its classes from the most basic.
    pub path: Option<String>,
    pub groups: Vec<PropertyGroup>,
    request: u64,
    pub pending: Option<u64>,
    pub pending_edit: Option<u64>,
    /// Open classes, by name. The node's own class opens first.
    pub open: HashSet<String>,
    /// The choice property whose options are listed.
    pub choosing: Option<String>,
    /// What filters the classes it lists.
    pub class_filter: String,
    /// Embedded resources, arrays and dictionaries opened in place, by chained name.
    pub expanded: HashSet<String>,
    /// What stays open on the other nodes, like Godot's inspector: dragging a
    /// node from the tree selects it for a moment, and the open array stays open.
    expanded_elsewhere: HashMap<String, HashSet<String>>,
    /// The resource being created, opened once the scene has it.
    pending_open: Option<String>,
    pub verify_points: HashMap<String, Point<Pixels>>,
    /// Scrolls the inspector, which grows long with every class open.
    pub scroll: gpui::ScrollHandle,
}

/// A region of a texture: of a sprite or of a StyleBoxTexture, or the one of an AtlasTexture.
fn cuts(property: &NodeProperty) -> bool {
    property.kind == "rect2" && matches!(property.name.rsplit_once('›'), Some((_, "region" | "region_rect")) | None) && (property.name.contains('›') || property.name == "region_rect")
}

/// Godot's own name for a new resource file, next to the scene: stage/new_standard_material_3d.tres.
fn default_resource_file(scene: &str, class: &str) -> String {
    let mut name = String::from("new_");
    let mut previous: Option<char> = None;
    for character in class.chars() {
        let boundary = match previous {
            Some(before) => (character.is_ascii_uppercase() && before.is_ascii_lowercase())
                || (character.is_ascii_digit() && before.is_ascii_alphabetic()),
            None => false,
        };
        if boundary {
            name.push('_');
        }
        name.push(character.to_ascii_lowercase());
        previous = Some(character);
    }
    let folder = std::path::Path::new(scene).parent().map(|folder| folder.slashed()).unwrap_or_default();
    if folder.is_empty() { format!("{name}.tres") } else { format!("{folder}/{name}.tres") }
}

pub(crate) fn short(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

/// How wide a field must be to show the longest number of a vector.
fn number_room(property: &NodeProperty) -> f32 {
    let longest = property.components().into_iter().map(|value| property.typed(value).chars().count()).max().unwrap_or(0);
    // Its margins and its letter, then the digits.
    10. + 4. + theme::field().1 * (0.75 + 0.63 * longest as f32)
}

fn hex(rgba: &[f64]) -> String {
    let channel = |index: usize| (rgba.get(index).copied().unwrap_or(0.).clamp(0., 1.) * 255.).round() as u32;
    let text = format!("#{:02X}{:02X}{:02X}", channel(0), channel(1), channel(2));
    // Transparency shows only where there is some.
    if rgba.len() == 4 && channel(3) < 255 { format!("{text}{:02X}", channel(3)) } else { text }
}

impl Properties {
    pub(crate) fn next_request(&mut self) -> u64 {
        self.request += 1;
        self.request
    }
}

impl Workbench {
    /// Asks Godot for the properties of the single selected node.
    pub(super) fn request_properties(&mut self) {
        if self.selecting.pressing() {
            return;
        }
        let [path] = self.selected_paths.as_slice() else {
            self.properties.path = None;
            self.properties.groups.clear();
            self.properties.pending = None;
            return;
        };
        let path = path.clone();
        if let Some(listed) = self.properties.path.clone().filter(|listed| *listed != path) {
            // The settings of the project stay open.
            let (settings, left) = std::mem::take(&mut self.properties.expanded).into_iter().partition::<HashSet<_>, _>(|name| name.starts_with(PREFIX));
            if !left.is_empty() {
                self.properties.expanded_elsewhere.insert(listed, left);
            }
            self.properties.expanded = self.properties.expanded_elsewhere.remove(&path).unwrap_or_default();
            self.properties.expanded.extend(settings);
            // Nothing may change the new node with the values of the last one.
            self.properties.groups.clear();
        }
        self.properties.request += 1;
        let request = self.properties.request;
        self.properties.pending = Some(request);
        let open: Vec<&String> = self.properties.expanded.iter().collect();
        self.send(&format!("node_properties {}", serde_json::json!({ "request": request, "path": path, "open": open })));
    }

    pub(super) fn set_properties(&mut self, path: String, groups: Vec<PropertyGroup>) {
        // Godot listed the node again after a change: its pictures may be out of date.
        self.previews.refresh();
        self.ramps.settle();
        self.values.settle();
        self.read_layer_names();
        if self.properties.path.as_deref() != Some(path.as_str()) {
            self.properties.choosing = None;
            if matches!(self.number_input.as_ref().map(|input| input.target), Some(InputTarget::NodeProperty(..) | InputTarget::NodePropertyText(..) | InputTarget::LayerName(..) | InputTarget::ClassFilter)) {
                self.number_input = None;
            }
            let class = self.nodes.iter().find(|row| row.path == path).map(|row| row.class.clone());
            // The node's own class and its script's variables open, like the top of Godot's inspector.
            // The groups of the Godot interface stay as they were for the last node.
            let kept: Vec<String> = self.properties.open.drain().filter(|key| key.contains('›')).collect();
            self.properties.open = groups
                .iter()
                .find(|group| Some(&group.name) == class.as_ref())
                .or_else(|| groups.iter().rev().find(|group| !group.script))
                .into_iter()
                .chain(groups.iter().filter(|group| group.script))
                .map(|group| group.name.clone())
                .chain(kept)
                .collect();
        } else {
            // A script attached to the listed node opens too. One that was closed stays closed.
            let listed: HashSet<&String> = self.properties.groups.iter().map(|group| &group.name).collect();
            let attached = groups.iter().filter(|group| group.script && !listed.contains(&group.name));
            self.properties.open.extend(attached.map(|group| group.name.clone()));
        }
        self.properties.path = Some(path);
        self.properties.groups = groups;
    }

    fn rows(&self, group: usize) -> Vec<(usize, &NodeProperty)> {
        if group == SETTINGS {
            return self.setting_rows();
        }
        if group == import::IMPORT {
            return self.import_rows();
        }
        if group == export::EXPORT {
            return self.export_rows();
        }
        if group == audio::AUDIO {
            return self.effect_rows();
        }
        let mut rows = Vec::new();
        if let Some(group) = self.properties.groups.get(group) {
            flatten(&group.properties, 0, &self.properties.expanded, &self.ramps, &mut rows);
        }
        rows
    }

    pub(crate) fn property(&self, group: usize, index: usize) -> Option<&NodeProperty> {
        self.rows(group).get(index).map(|(_, property)| *property)
    }

    /// Opens or closes an embedded resource or an array. Godot lists its content when it opens.
    fn toggle_resource(&mut self, name: &str) {
        if !self.properties.expanded.remove(name) {
            self.properties.expanded.insert(name.to_owned());
            if name.starts_with(PREFIX) {
                self.list_project();
            } else if name.starts_with(export::PREFIX) {
                self.list_exports();
            } else {
                self.request_properties();
            }
        }
    }

    /// The node the inspector changes. Its properties may still be on their way.
    fn edited_path(&self) -> Result<String, String> {
        match self.inspected().paths.as_slice() {
            [path] => Ok(path.clone()),
            _ => Err("Sélectionnez un seul nœud.".into()),
        }
    }

    /// Asks Godot whether the empty slot takes this class, then writes it as an embedded resource.
    pub(super) fn new_resource(&mut self, name: &str, class: &str) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let path = self.edited_path()?;
        self.properties.request += 1;
        let request = self.properties.request;
        self.properties.pending_edit = Some(request);
        self.properties.pending_open = Some(name.to_owned());
        self.send(&format!(
            "node_resource_new {}",
            serde_json::json!({ "request": request, "path": path, "property": name, "class": class })
        ));
        Ok(())
    }

    /// Asks Godot whether a file of the project fits the property, or whether it
    /// may go empty, then writes it as an external resource.
    pub(super) fn set_resource_file(&mut self, name: &str, file: Option<String>) -> Result<(), String> {
        if name.starts_with(PREFIX) {
            return self.edit_setting(name, serde_json::json!(file.unwrap_or_default()));
        }
        if name.starts_with(import::PREFIX) {
            return self.edit_import(name, serde_json::json!(file.unwrap_or_default()));
        }
        if name.starts_with(export::PREFIX) {
            return self.edit_export(name, serde_json::json!(file.unwrap_or_default()));
        }
        let path = self.edited_path()?;
        self.set_node_resource_file(&path, name, file)
    }

    /// [`Self::set_resource_file`] for a node given by its path.
    pub(super) fn set_node_resource_file(&mut self, path: &str, name: &str, file: Option<String>) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        self.properties.request += 1;
        let request = self.properties.request;
        self.properties.pending_edit = Some(request);
        // An embedded resource that goes is no longer open.
        self.properties.expanded.retain(|open| open != name && !open.starts_with(&format!("{name}›")));
        self.send(&format!(
            "node_resource_file {}",
            serde_json::json!({ "request": request, "path": path, "property": name, "file": file.unwrap_or_default() })
        ));
        Ok(())
    }

    /// A listed property, by its chained name.
    pub(crate) fn find_property(&self, name: &str) -> Option<&NodeProperty> {
        fn search<'a>(properties: &'a [NodeProperty], name: &str) -> Option<&'a NodeProperty> {
            properties.iter().find_map(|property| (property.name == name).then_some(property).or_else(|| search(&property.children, name)))
        }
        if name.starts_with(PREFIX) {
            return self.project.properties().find_map(|property| search(std::slice::from_ref(property), name));
        }
        if name.starts_with(import::PREFIX) {
            return self.imports.properties().find(|property| property.name == name);
        }
        if name.starts_with(export::PREFIX) {
            return self.exports.properties().find_map(|property| search(std::slice::from_ref(property), name));
        }
        if name.starts_with(audio::PREFIX) {
            return self.audio.properties().find(|property| property.name == name);
        }
        self.properties.groups.iter().find_map(|group| search(&group.properties, name))
    }

    /// The name of a material's `shader` slot, and the type a new shader starts with.
    pub(crate) fn shader_slot(&self, group: usize, index: usize) -> Option<(String, String)> {
        let property = self.property(group, index).filter(|property| !property.shader_type.is_empty())?;
        Some((property.name.clone(), property.shader_type.clone()))
    }

    /// The embedded resource a chained property sits in, or empty for the node.
    fn owner_resource(&self, name: &str) -> String {
        let Some((parent, _)) = name.rsplit_once('›') else { return String::new() };
        self.find_property(parent).map(|property| property.resource_id.clone()).unwrap_or_default()
    }

    /// Whether more than one property of the scene uses this embedded resource.
    pub(super) fn resource_shared(&self, property: &NodeProperty) -> bool {
        !property.resource_id.is_empty() && self.document.text().matches(&format!("SubResource(\"{}\")", property.resource_id)).count() > 1
    }

    /// Gives this property its own copy of a shared embedded resource, as Godot's "Make Unique".
    pub(super) fn make_unique(&mut self, name: &str, resource_id: &str) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let path = self.edited_path()?;
        let owner = self.owner_resource(name);
        let property = name.rsplit('›').next().unwrap_or(name);
        let change = self.document.make_resource_unique(&path, &owner, property, resource_id, &[])?;
        self.stage_edit(change)
    }

    /// Asks Godot to write an embedded resource to a new file of the project.
    pub(super) fn save_resource(&mut self, group: usize, index: usize, file: &str) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let property = self.property(group, index).cloned().ok_or("Cette propriété n’existe plus.")?;
        let file = file.trim().trim_start_matches("res://").trim_start_matches('/');
        if file.is_empty() || !file.ends_with(".tres") || file.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
            return Err("Entrez un chemin de fichier .tres dans le projet, par exemple stage/sol.tres.".into());
        }
        self.files.new_file(std::path::Path::new(file)).map_err(|error| error.to_string())?;
        let path = self.edited_path()?;
        self.properties.request += 1;
        let request = self.properties.request;
        self.properties.pending_edit = Some(request);
        // The saved file stays open in place, and its edits go to the file.
        self.send(&format!(
            "node_resource_save {}",
            serde_json::json!({ "request": request, "path": path, "property": property.name, "file": format!("res://{file}") })
        ));
        Ok(())
    }

    /// Godot wrote the file in its copy: the source project gets the same text, then the scene names it.
    pub(super) fn resource_saved(&mut self, path: &str, embedded: &str, file: &str, text: &str, uid: &str, kind: &str) -> Result<(), String> {
        let relative = file.strip_prefix("res://").ok_or("Ce chemin de fichier n’est pas valide.")?;
        let target = self.files.new_file(std::path::Path::new(relative)).map_err(|error| error.to_string())?;
        let external = crate::document::ExternalFile { kind, uid, path: file };
        let change = self.document.save_resource_as(path, embedded, &external)?;
        std::fs::write(&target, text).map_err(|error| format!("Impossible d’écrire {file}. {error}"))?;
        if let Err(error) = self.stage_edit(change) {
            let _ = std::fs::remove_file(&target);
            return Err(error);
        }
        self.files.refresh();
        Ok(())
    }

    /// The new resource is in the scene: it opens like Godot's inspector opens it.
    pub(super) fn resource_created(&mut self) {
        if let Some(name) = self.properties.pending_open.take() {
            self.properties.expanded.insert(name);
        }
    }

    /// Sends a new value to Godot, which answers with the scene line to write.
    pub(super) fn edit_property(&mut self, name: &str, value: serde_json::Value) -> Result<(), String> {
        if name.starts_with(PREFIX) {
            return self.edit_setting(name, value);
        }
        if name.starts_with(import::PREFIX) {
            return self.edit_import(name, value);
        }
        if name.starts_with(export::PREFIX) {
            return self.edit_export(name, value);
        }
        if name.starts_with(audio::PREFIX) {
            return self.edit_effect(name, value);
        }
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let path = self.edited_path()?;
        if self.canvas_scene() && matches!(name, "anchor_left" | "anchor_top" | "anchor_right" | "anchor_bottom") {
            let request = self.properties.next_request();
            self.send_command(&format!("canvas_anchor {}", serde_json::json!({ "id": request, "path": path, "name": name, "value": value })))
                .map_err(|error| error.to_string())?;
            self.properties.pending_edit = Some(request);
            return Ok(());
        }
        let action = Action::SetProperty { node: path, property: name.to_owned(), value };
        self.compute(vec![action], Focus::Touched, Box::new(|this, plan| {
            this.properties.pending_edit = None;
            let unchanged = plan.as_ref().is_ok_and(Plan::is_empty);
            let result = plan.map_err(|refusal| refusal.reason).and_then(|plan| this.apply(plan));
            if unchanged || result.is_err() {
                // No scene is coming to replace the dragged value.
                this.end_live();
                this.ramps.settle();
                this.values.settle();
            }
            if let Err(error) = &result {
                this.refuse_edit("property edit failed", error.clone());
            }
            result
        }))?;
        // The fields wait for it.
        self.properties.pending_edit = self.actions.request();
        Ok(())
    }

    pub(super) fn apply_canvas_preset(&mut self, preset: u8) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let [path] = self.selected_paths.as_slice() else {
            return Err("Sélectionnez un seul Control.".into());
        };
        self.properties.request += 1;
        let id = self.properties.request;
        self.send_command(&format!("canvas_preset {}", serde_json::json!({ "id": id, "path": path, "preset": preset })))
            .map_err(|error| error.to_string())?;
        self.properties.pending_edit = Some(id);
        self.canvas_presets = false;
        Ok(())
    }

    /// Validates a typed property field.
    pub(super) fn finish_property_input(&mut self, group: usize, index: usize, component: usize, text: &str, untouched: bool) -> Result<(), String> {
        let property = self.property(group, index).cloned().ok_or("Cette propriété n’existe plus.")?;
        // A field shows three decimals: left as it is, it keeps the others.
        let shown = match property.components().get(component) {
            Some(value) if property.kind.starts_with("vector") || property.kind == "rect2" => property.typed(*value),
            _ => property.display(),
        };
        if untouched && text == shown {
            return Ok(());
        }
        let value = property.parse(component, text)?;
        if value == property.value {
            return Ok(());
        }
        self.edit_property(&property.name, value)
    }

    pub(crate) fn property_point(&self, name: String, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        (self.modes.session || self.modes.properties || self.modes.materials || self.modes.new_resource || self.modes.sliders || self.modes.cells || self.modes.tile_set || self.modes.particles || self.modes.cells_edit || self.modes.sprites || self.modes.region || self.modes.compare || self.modes.batch || self.modes.project || self.modes.import || self.modes.model || self.modes.export || self.modes.scripts || self.modes.magnet || self.modes.layers || self.modes.groups || self.modes.daylight || self.modes.audio || self.modes.comfort).then(|| {
            let entity = cx.entity();
            crate::workspaces::hit_box(move |hitbox, cx| {
                entity.update(cx, |this, _| {
                    let point = this.test.mark(name.clone(), hitbox);
                    this.properties.verify_points.insert(name.clone(), point);
                });
            })
        })
    }

    /// For the tests: every section of Godot's inspector.
    fn open_sections(&mut self) {
        let keys = self.properties.groups.iter().flat_map(|group| group.properties.iter().filter(|property| !property.group.is_empty()).map(|property| format!("{}›{}", group.name, property.group)));
        let keys = keys.filter(|key| key != "Node3D›Transform").collect::<Vec<_>>();
        self.properties.open.extend(keys);
    }

    /// The properties as Godot's inspector shows them: a header for each class,
    /// from the node's own to Node, its loose properties, then its groups. The
    /// transform and the visibility come from the gizmo's side, under Node3D.
    pub(super) fn godot_properties(&self, row: &crate::SceneNode, transform: Option<[Div; 3]>, visibility: bool, cx: &mut Context<Self>) -> Vec<Div> {
        let filter = self.property_filter();
        let found = |text: &str| filter.is_empty() || text.to_lowercase().contains(&filter);
        let inspected = self.inspected();
        let ready = inspected.paths.len() == 1 && self.properties.path.as_ref() == Some(&inspected.path);
        let mut transform = transform;
        let mut sections = Vec::new();
        for (group_index, group) in self.properties.groups.iter().enumerate().rev().filter(|_| ready) {
            let mut loose: Vec<Div> = Vec::new();
            let mut groups: Vec<Div> = Vec::new();
            // What Godot lists beside the fields of the transform and the visibility.
            let mut beside: [Vec<Div>; 2] = Default::default();
            let own = group.name == "Node3D" && transform.is_some();
            // The groups shown at depth 0; what an open resource holds follows it.
            let mut current = String::new();
            let mut kept = false;
            let mut open = true;
            for (index, (depth, property)) in self.rows(group_index).into_iter().enumerate() {
                if depth == 0 {
                    kept = found(&property.label) || found(&property.name);
                    if property.group != current {
                        current = property.group.clone();
                        let key = format!("{}›{current}", group.name);
                        open = !filter.is_empty()
                            || if own && current == "Transform" { !self.properties.open.contains(TRANSFORM_CLOSED) } else { self.properties.open.contains(&key) };
                        let named = self.properties.groups[group_index].properties.iter().filter(|other| other.group == current).any(|other| found(&other.label) || found(&other.name));
                        if !current.is_empty() && named && !(own && matches!(current.as_str(), "Transform" | "Visibility")) {
                            groups.push(div().flex_none().child(self.godot_section(key, &current, open, cx)));
                        }
                    }
                }
                if !kept || !(open || current.is_empty()) {
                    continue;
                }
                let line = self.property_row(group_index, index, depth, property, cx).flex_none();
                match current.as_str() {
                    "" => loose.push(line),
                    "Transform" if own => beside[0].push(line.ml(px(12.))),
                    "Visibility" if own => beside[1].push(line.ml(px(12.))),
                    _ => groups.push(line.ml(px(12.))),
                }
            }
            if group.name == "Node3D" && let Some(fields) = transform.take() {
                groups.splice(0..0, self.godot_transform_sections(row, fields, beside, visibility, &filter, cx));
            }
            if !loose.is_empty() || !groups.is_empty() {
                sections.push(self.godot_category(&group.name, cx));
                sections.extend(loose);
                sections.extend(groups);
            }
        }
        // Godot has not listed the properties yet, or shows this node without them.
        if let Some(fields) = transform.take() {
            let lines = self.godot_transform_sections(row, fields, Default::default(), visibility, &filter, cx);
            if !lines.is_empty() {
                sections.push(self.godot_category("Node3D", cx));
                sections.extend(lines);
            }
        }
        if sections.is_empty() && !filter.is_empty() {
            sections.push(div().p_2().text_color(rgb(theme::get().muted)).child("Aucune propriété de ce nom."));
        }
        sections
    }

    fn godot_transform_sections(&self, row: &crate::SceneNode, fields: [Div; 3], beside: [Vec<Div>; 2], visibility: bool, filter: &str, cx: &mut Context<Self>) -> Vec<Div> {
        let found = |names: &[&str]| filter.is_empty() || names.iter().any(|name| name.contains(filter));
        let [transform, visible] = beside;
        let mut lines = Vec::new();
        let own = found(&["transform", "position", "rotation", "scale"]);
        if own || !transform.is_empty() {
            // Closed only on purpose: these are the fields used most.
            let open = !self.properties.open.contains(TRANSFORM_CLOSED);
            lines.push(div().flex_none().child(self.godot_section(TRANSFORM_CLOSED.into(), "Transform", open, cx)));
            if open {
                lines.extend(own.then_some(fields).into_iter().flatten());
                lines.extend(transform);
            }
        }
        if let Some(seen) = row.seen.filter(|_| found(&["visibility", "visible"]) || !visible.is_empty()) {
            let key = "Node3D›Visibility";
            let open = !filter.is_empty() || self.properties.open.contains(key);
            lines.push(div().flex_none().child(self.godot_section(key.into(), "Visibility", open, cx)));
            if open {
                lines.push(self.visibility_row(seen, visibility && !self.busy(), cx).ml(px(12.)));
                lines.extend(visible);
            }
        }
        lines
    }

    /// One collapsible section per class, under the inspector's own sections.
    pub(super) fn property_sections(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let inspected = self.inspected();
        if inspected.paths.len() != 1 || self.properties.path.as_ref() != Some(&inspected.path) {
            return Vec::new();
        }
        let mut sections = Vec::new();
        for (group_index, group) in self.properties.groups.iter().enumerate().rev() {
            let open = self.properties.open.contains(&group.name);
            let name = group.name.clone();
            let mut section = div()
                .flex()
                .flex_none()
                .flex_col()
                .gap_1()
                .p_1()
                .rounded(crate::theme::medium())
                .bg(rgb(theme::get().chrome))
                .child(
                    div()
                        .id(format!("property-group-{name}"))
                        .relative()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_1()
                        .h(theme::tall(22.))
                        .rounded(crate::theme::small())
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::get().control)))
                        .text_size(theme::text(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .children(self.property_point(format!("group:{name}"), cx))
                        .child(theme::fold_arrow(open))
                        .child(
                            div()
                                .id("name")
                                .relative()
                                .min_w_0()
                                .children(self.property_point(format!("name:group:{name}"), cx))
                                .tooltip(theme::hint(name.clone()))
                                .child(div().truncate().child(name.clone())),
                        )
                        .child(
                            div()
                                .ml_auto()
                                .text_size(theme::text(11.))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .text_color(rgb(theme::get().disabled))
                                .child(group.properties.len().to_string()),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if !this.properties.open.remove(&name) {
                                    this.properties.open.insert(name.clone());
                                }
                                cx.notify();
                            }),
                        ),
                );
            if open {
                // The group shown at each depth: back from an open array or resource, the group goes on.
                let mut shown: Vec<String> = Vec::new();
                for (index, (depth, property)) in self.rows(group_index).into_iter().enumerate() {
                    shown.truncate(depth + 1);
                    shown.resize(depth + 1, String::new());
                    if shown[depth] != property.group {
                        shown[depth] = property.group.clone();
                        if !property.group.is_empty() {
                            section = section.child(
                                div()
                                    .px_1()
                                    .pl(px(4. + depth as f32 * 12.))
                                    .pt_1()
                                    .text_size(theme::text(10.))
                                    .text_color(rgb(theme::get().disabled))
                                    .child(property.group.clone()),
                            );
                        }
                    }
                    section = section.child(self.property_row(group_index, index, depth, property, cx));
                }
            }
            sections.push(section);
        }
        sections
    }

    /// The room that the value of a property needs next to its name. With less,
    /// it goes on a line of its own, where Godot puts its vectors.
    fn value_room(&self, property: &NodeProperty, picture: bool) -> Pixels {
        let text = theme::field().1;
        let buttons = [!property.script.is_empty() || cuts(property), property.removable, property.movable, property.droppable].into_iter().filter(|shown| *shown).count() as f32 * 26.;
        let numbers = property.components().len() as f32;
        px(match property.kind.as_str() {
            "vector2" | "vector3" | "vector4" | "rect2" => numbers * number_room(property) + (numbers - 1.) * 4.,
            "resource" if picture => 48. + 40. + buttons,
            "resource" if !property.opens() && !property.choices.is_empty() => text * 8.6,
            "color" => 24. + 36. + buttons,
            _ => (text * 3.5).max(36.) + buttons,
        })
    }

    pub(crate) fn property_row(&self, group: usize, index: usize, depth: usize, property: &NodeProperty, cx: &mut Context<Self>) -> Div {
        let idle = !self.busy() && self.properties.pending_edit.is_none();
        let editable = property.editable && idle;
        // A drag shows its value until Godot lists the node again.
        let dragged = self.values.shown(&property.name).map(|value| NodeProperty { value: value.clone(), ..property.clone() });
        let property = dragged.as_ref().unwrap_or(property);
        let indent = depth as f32 * 12.;
        // What opens under a row starts under its value, or at the left of a narrow panel.
        let narrow = match group {
            SETTINGS => self.project.rows.bounds().size.width < px(416.),
            export::EXPORT | import::IMPORT => false,
            _ => self.inspector_pane.size.width < px(236.),
        };
        let under_names = |start: f32| px(if narrow { 12. } else { start });
        let under = under_names(118. - indent.min(60.));
        let picture = self
            .properties
            .path
            .as_ref()
            .filter(|_| property.kind == "resource")
            .and_then(|node| self.previews.picture(&crate::previews::node_key(node, &property.name)))
            // The picture of the last resource stays until Godot draws again: an empty slot has none.
            .filter(|_| property.display() != "Vide");
        let room = self.value_room(property, picture.is_some());
        let row = div()
            .flex()
            .flex_col()
            .gap_1()
            .px_1()
            .pl(px(4. + indent))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_2()
                    .gap_y(px(2.))
                    .min_h(px(theme::field().0 + 2.))
                    .child(
                        div()
                            // An element's index is short: its value and buttons get the room.
                            .w(px(if property.removable && property.label.parse::<usize>().is_ok() {
                                24.
                            } else {
                                // The names of settings are longer, and their panel is wider.
                                (match group {
                                    SETTINGS => 200.,
                                    export::EXPORT => 170.,
                                    // Godot gives the names half of the inspector.
                                    _ if theme::godot_style() => ((f32::from(self.inspector_pane.size.width) - 34.) / 2.).max(110.),
                                    _ => 110.,
                                } - indent).max(50.)
                            }))
                            // In a narrow panel, the names take half of it.
                            .max_w(gpui::relative(0.5))
                            .flex_none()
                            .flex()
                            .items_center()
                            .text_size(px(theme::field().1))
                            .text_color(rgb(if !property.editable { theme::get().disabled } else if theme::godot_style() { theme::get().text } else { theme::get().muted }))
                            .child(
                                div()
                                    .id(format!("label-{}", property.name))
                                    .flex_1()
                                    .min_w_0()
                                    .relative()
                                    // A long name is cut: the pointer shows it whole. The layout check
                                    // lets a name be cut under this point only.
                                    .when(narrow || property.label.chars().count() > 10, |label| {
                                        label.children(self.property_point(format!("name:{}", property.name), cx)).tooltip(theme::hint(property.label.clone()))
                                    })
                                    .child(div().truncate().child(property.label.clone())),
                            )
                            .children(self.revert_button(property, idle, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_grow(1.)
                            .flex_shrink(1.)
                            .flex_basis(room)
                            .min_w_0()
                            // Godot's picture of a material, a mesh or a texture, as in its inspector.
                            .children(picture.map(|picture| gpui::img(picture).size(px(40.)).flex_none().rounded(crate::theme::small())))
                            .child({
                                let widget = self.resource_drop(self.property_widget(group, index, property, editable, cx), property, idle, cx);
                                // Godot's fields fill the other half, over a darker background.
                                if theme::godot_style() && property.kind != "other" && property.layers.is_empty() { widget.flex_1().min_w_0().when(property.kind == "resource", |widget| widget.pl(px(4.))).rounded(px(3.)).bg(rgb(theme::get().field)) } else { widget }
                            })
                            .when(!property.script.is_empty(), |line| line.child(self.open_shader_button(property, cx)))
                            .when(cuts(property) && editable, |line| line.child(self.region_button(&property.name, cx)))
                            .when(property.removable, |line| line.child(self.element_buttons(property, editable, cx)))
                            .when(property.droppable && !matches!(property.display().as_str(), "Vide" | ""), |line| line.child(self.clear_button(property, idle, cx))),
                    ),
            )
            // An embedded resource's own actions, on a line of their own like a small menu.
            .when(property.droppable && property.embedded && !property.resource_id.is_empty(), |row| {
                row.child(div().pl(under).child(self.embedded_buttons(group, index, property, idle, cx)))
            })
            // An open file: its edits change every scene that uses it.
            .when(!property.file.is_empty() && self.properties.expanded.contains(&property.name), |row| {
                row.child(
                    div()
                        .pl(under)
                        .text_size(theme::text(10.))
                        .text_color(rgb(theme::get().disabled))
                        .child(format!("Modifie {}", property.file.trim_start_matches("res://"))),
                )
            });
        // A gradient or a curve is drawn under its row, wide enough to drag its points.
        let ramp = if property.ramp.is_some() && self.properties.expanded.contains(&property.name) { self.ramp_editor(property, idle, cx) } else { None };
        let row = row.children(ramp).children(self.color_picker(property, editable, cx)).children(self.layer_grid(group, index, property, editable, cx));
        // The file of a new shader, typed under its row.
        let row = if self.number_input.as_ref().is_some_and(|input| input.target == InputTarget::ShaderFile(group, index)) {
            let text = self.number_input.as_ref().map(|input| input.text.clone()).unwrap_or_default();
            row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl(px(12.))
                    .child(div().flex_none().text_size(px(theme::field().1)).text_color(rgb(theme::get().muted)).child("Créer res://"))
                    .child(self.property_field(InputTarget::ShaderFile(group, index), "", text, true, format!("shaderfile:{}", property.name), cx)),
            )
        } else {
            row
        };
        // The file an embedded resource is saved to, typed under its row.
        let row = if self.number_input.as_ref().is_some_and(|input| input.target == InputTarget::ResourceSave(group, index)) {
            let text = self.number_input.as_ref().map(|input| input.text.clone()).unwrap_or_default();
            row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl(px(12.))
                    .child(div().flex_none().text_size(px(theme::field().1)).text_color(rgb(theme::get().muted)).child("Enregistrer sous res://"))
                    .child(self.property_field(InputTarget::ResourceSave(group, index), "", text, true, format!("savefile:{}", property.name), cx)),
            )
        } else {
            row
        };
        if self.properties.choosing.as_deref() != Some(property.name.as_str()) || !editable {
            return row;
        }
        if property.kind == "resource" {
            // A long list takes the width of the panel: some names are long too.
            let start = if property.choices.len() > FILTERED { px(12.) } else { under };
            return row.child(self.class_list(property, cx).pl(start));
        }
        let current = property.value.as_i64();
        row.child(div().flex().flex_wrap().gap_1().pl(match group {
            SETTINGS => under_names(208.),
            export::EXPORT => under_names(178.),
            // The panel is narrow, and the names of the choices are long.
            import::IMPORT => px(12.),
            _ => under_names(118.),
        }).children(property.options.iter().map(|option| {
            let (name, value) = (property.name.clone(), option.value);
            theme::control(option.label.clone(), Some(value) == current)
                .relative()
                .h(px(theme::field().0))
                .text_size(px(theme::field().1))
                .children(self.property_point(format!("option:{name}:{value}"), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.properties.choosing = None;
                        if Some(value) != current
                            && let Err(error) = this.edit_property(&name, serde_json::json!(value))
                        {
                            this.refuse(error);
                        }
                        cx.notify();
                    }),
                )
        })))
    }

    /// Shows a slot of the node as an empty one with more classes than the list holds, for the layout check.
    #[cfg(feature = "testing")]
    pub(crate) fn list_test_classes(&mut self, name: &str, first: [&str; 2]) {
        let property = self.properties.groups.iter_mut().flat_map(|group| &mut group.properties).find(|property| property.name == name).expect("a listed slot");
        property.text = "Vide".into();
        property.embedded = false;
        property.file.clear();
        property.editable = true;
        property.choices = first.iter().map(|class| (*class).to_owned()).chain((0..LISTED).map(|number| format!("Class{number}Mesh"))).collect();
        self.properties.choosing = Some(name.to_owned());
        self.number_input = Some(NumberInput { target: InputTarget::ClassFilter, text: String::new(), select_all: false });
    }

    /// Opens or closes the classes an empty slot can create. A long list takes the keys for its filter.
    fn toggle_classes(&mut self, name: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.number_input.take_if(|input| input.target == InputTarget::ClassFilter);
        self.properties.class_filter.clear();
        if self.properties.choosing.as_deref() == Some(name) {
            self.properties.choosing = None;
            self.status.clear();
            return;
        }
        self.properties.choosing = Some(name.to_owned());
        if self.find_property(name).is_some_and(|property| property.choices.len() > FILTERED) {
            self.number_input = Some(NumberInput { target: InputTarget::ClassFilter, text: String::new(), select_all: false });
            self.status = "Tapez pour filtrer · Entrée prend le premier choix · Échap pour annuler".into();
            window.focus(&self.focus, cx);
        }
    }

    /// Entrée in the filter: the first class it leaves.
    pub(crate) fn take_first_class(&mut self, filter: &str) -> Result<(), String> {
        let name = self.properties.choosing.clone().ok_or("Cette liste est fermée.")?;
        let class = self.find_property(&name).and_then(|property| property.choices.iter().find(|class| named(class, filter))).cloned().ok_or("Rien ne correspond.")?;
        self.new_resource(&name, &class)?;
        self.properties.choosing = None;
        Ok(())
    }

    /// The classes of this slot that the filter leaves.
    fn found_classes<'a>(&self, property: &'a NodeProperty) -> Vec<&'a String> {
        let filter = self.filter_text(InputTarget::ClassFilter, &self.properties.class_filter);
        property.choices.iter().filter(|class| named(class, filter)).collect()
    }

    /// Their names, for the tests.
    pub(crate) fn shown_classes(&self, name: &str) -> Vec<String> {
        self.find_property(name).map(|property| self.found_classes(property).into_iter().take(LISTED).cloned().collect()).unwrap_or_default()
    }

    /// The classes an empty slot can create, under its row.
    fn class_list(&self, property: &NodeProperty, cx: &mut Context<Self>) -> Div {
        let found = self.found_classes(property);
        let left = found.len().saturating_sub(LISTED);
        let note = |text: String| div().text_size(theme::text(10.)).text_color(rgb(theme::get().disabled)).child(text);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .when(property.choices.len() > FILTERED, |list| {
                list.child(div().flex().child(self.filter_field(InputTarget::ClassFilter, &self.properties.class_filter, "Filtrer les classes", cx)))
            })
            .when(found.is_empty(), |list| list.child(note("Rien ne correspond.".into())))
            .child(div().flex().flex_wrap().gap_1().children(found.into_iter().take(LISTED).map(|class| {
                let (name, class) = (property.name.clone(), class.clone());
                theme::short_control(class.clone())
                    .id(format!("new-{class}"))
                    .relative()
                    .tooltip(theme::hint(class.clone()))
                    .h(px(theme::field().0))
                    .text_size(px(theme::field().1))
                    .children(self.property_point(format!("new:{name}:{class}"), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.properties.choosing = None;
                            this.number_input.take_if(|input| input.target == InputTarget::ClassFilter);
                            this.status.clear();
                            if let Err(error) = this.new_resource(&name, &class) {
                                this.refuse(error);
                            }
                            cx.notify();
                        }),
                    )
            })))
            .when(left > 0, |list| list.child(note(format!("{left} autres classes : tapez une partie de leur nom."))))
    }

    /// A resource slot takes a file dragged from Fichiers, such as a texture or a material.
    fn resource_drop(&self, widget: Div, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> Div {
        if !property.droppable || !editable {
            return widget;
        }
        let name = property.name.clone();
        let widget = widget.when(property.kind == "string", |widget| {
            let name = name.clone();
            widget.drag_over::<crate::files::SceneFileDrag>(|style, _, _, _| style.bg(rgb(theme::get().selected)).rounded(crate::theme::small())).on_drop(cx.listener(
                move |this, drag: &crate::files::SceneFileDrag, _, cx| {
                    if let Err(error) = this.set_resource_file(&name, Some(format!("res://{}", drag.0.slashed()))) {
                        this.refuse(error);
                    }
                    cx.notify();
                },
            ))
        });
        widget
            .drag_over::<crate::files::ProjectFileDrag>(|style, _, _, _| style.bg(rgb(theme::get().selected)).rounded(crate::theme::small()))
            .on_drop(cx.listener(move |this, drag: &crate::files::ProjectFileDrag, _, cx| {
                if let Err(error) = this.set_resource_file(&name, Some(drag.resource_path())) {
                    this.refuse(error);
                }
                cx.notify();
            }))
    }

    /// "Unique" copies a shared embedded resource for this property; 💾 saves it as a file.
    fn embedded_buttons(&self, group: usize, index: usize, property: &NodeProperty, enabled: bool, cx: &mut Context<Self>) -> Div {
        let shared = self.resource_shared(property);
        let (name, id) = (property.name.clone(), property.resource_id.clone());
        let file = default_resource_file(&self.scene, &property.text);
        let unique = shared.then(|| {
            let (name, id) = (name.clone(), id.clone());
            theme::action("Unique", enabled)
                .relative()
                .h(px(theme::field().0))
                .px_1()
                .text_size(px(theme::field().1))
                .children(self.property_point(format!("unique:{name}"), cx))
                .when(enabled, |button| {
                    button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(error) = this.make_unique(&name, &id) {
                                this.refuse(error);
                            }
                            cx.notify();
                        }),
                    )
                })
        });
        div().flex().flex_none().gap_1().children(unique).child(
            theme::action("Enregistrer…", enabled)
                .relative()
                .h(px(theme::field().0))
                .px_1()
                .text_size(px(theme::field().1))
                .children(self.property_point(format!("save:{name}"), cx))
                .when(enabled, |button| {
                    button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.number_input = Some(NumberInput { target: InputTarget::ResourceSave(group, index), text: file.clone(), select_all: true });
                            this.status = "Entrée pour enregistrer · Échap pour annuler".into();
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }),
                    )
                }),
        )
    }

    /// Opens the shader of a material in the Script panel.
    fn open_shader_button(&self, property: &NodeProperty, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let (name, file) = (property.name.clone(), property.script.clone());
        theme::icon_action(crate::icons::EDIT, true)
            .id(format!("open-shader-{name}"))
            .relative()
            .flex_none()
            .size(theme::tall(20.))
            .tooltip(theme::hint("Ouvrir le shader"))
            .children(self.property_point(format!("edit:{name}"), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.open_resource_script(&file, cx);
                    cx.notify();
                }),
            )
    }

    /// Opens the window that cuts the texture.
    fn region_button(&self, name: &str, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let name = name.to_owned();
        theme::icon_action("RegionEdit", true)
            .id(format!("region-{name}"))
            .relative()
            .flex_none()
            .size(theme::tall(20.))
            .tooltip(theme::hint("Modifier la région dans l’image"))
            .children(self.property_point(format!("region:{name}"), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    this.open_region(&name);
                    cx.notify();
                }),
            )
    }

    /// Empties a resource slot, as Godot's inspector clears it.
    fn clear_button(&self, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> Div {
        let name = property.name.clone();
        theme::icon_action(crate::icons::REMOVE, editable)
            .relative()
            .flex_none()
            .size(theme::tall(20.))
            .children(self.property_point(format!("clear:{name}"), cx))
            .when(editable, |button| {
                button.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(error) = this.set_resource_file(&name, None) {
                            this.refuse(error);
                        }
                        cx.notify();
                    }),
                )
            })
    }

    /// Moves an array element up, or removes an element or a dictionary entry, as in Godot's inspector.
    fn element_buttons(&self, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> Div {
        let button = |icon: &'static str, action: &'static str, enabled: bool, cx: &mut Context<Self>| {
            let name = property.name.clone();
            theme::icon_action(icon, enabled)
                .relative()
                .size(theme::tall(20.))
                .children(self.property_point(format!("{action}:{name}"), cx))
                .when(enabled, |button| {
                    button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(error) = this.edit_property(&name, serde_json::json!({ action: true })) {
                                this.refuse(error);
                            }
                            cx.notify();
                        }),
                    )
                })
        };
        div()
            .flex()
            .flex_none()
            .gap_1()
            .children(property.movable.then(|| button(crate::icons::PREVIOUS, "up", editable, cx)))
            .child(button(crate::icons::REMOVE, "remove", editable, cx))
    }

    fn property_widget(&self, group: usize, index: usize, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> Div {
        let name = property.name.clone();
        match property.kind.as_str() {
            "bool" => {
                let on = property.value.as_bool() == Some(true);
                theme::control(property.display(), on)
                    .relative()
                    .h(px(theme::field().0))
                    .text_size(px(theme::field().1))
                    .children(self.property_point(format!("prop:{name}"), cx))
                    .when(editable, |toggle| {
                        toggle.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Err(error) = this.edit_property(&name, serde_json::json!(!on)) {
                                    this.refuse(error);
                                }
                                cx.notify();
                            }),
                        )
                    })
            }
            "resource" | "array" | "dictionary" if property.opens() => {
                let open = self.properties.expanded.contains(&name);
                theme::control("", open)
                    .gap_1()
                    .child(div().min_w_0().truncate().child(property.display()))
                    .child(theme::fold_arrow(open))
                    .relative()
                    // A long file name shrinks, so the buttons after it stay in the panel.
                    .min_w_0()
                    .justify_start()
                    .truncate()
                    .h(px(theme::field().0))
                    .text_size(px(theme::field().1))
                    .children(self.property_point(format!("res:{name}"), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_resource(&name);
                            cx.notify();
                        }),
                    )
            }
            // A shader is a file of its own: its name is typed first.
            "resource" if !property.shader_type.is_empty() && property.display() == "Vide" => {
                theme::action("Nouveau shader…", editable)
                    .relative()
                    .h(px(theme::field().0))
                    .text_size(px(theme::field().1))
                    .children(self.property_point(format!("prop:{name}"), cx))
                    .when(editable, |button| {
                        button.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                let text = this.default_shader_file();
                                this.number_input = Some(NumberInput { target: InputTarget::ShaderFile(group, index), text, select_all: true });
                                this.status = "Entrée pour créer le shader · Échap pour annuler".into();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            }),
                        )
                    })
            }
            "resource" if !property.choices.is_empty() => div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().min_w_0().truncate().text_size(px(theme::field().1)).text_color(rgb(theme::get().disabled)).child(property.display()))
                .child(
                    theme::action("Nouveau", editable)
                        .flex_none()
                        .pl(px(5.))
                        .pr(px(1.))
                        .gap_1()
                        .child(theme::menu_arrow())
                        .relative()
                        .h(px(theme::field().0))
                        .text_size(px(theme::field().1))
                        .children(self.property_point(format!("prop:{name}"), cx))
                        .when(editable, |button| {
                            button.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.toggle_classes(&name, window, cx);
                                    cx.notify();
                                }),
                            )
                        }),
                ),
            "enum" => theme::short_action(property.display(), editable)
                .gap_1()
                .child(theme::menu_arrow())
                .relative()
                .h(px(theme::field().0))
                .text_size(px(theme::field().1))
                .children(self.property_point(format!("prop:{name}"), cx))
                .when(editable, |button| {
                    button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.properties.choosing =
                                if this.properties.choosing.as_deref() == Some(name.as_str()) { None } else { Some(name.clone()) };
                            cx.notify();
                        }),
                    )
                }),
            // The cells are under the row.
            "int" if !property.layers.is_empty() => div(),
            "int" | "float" => self.number_field(property, 0, InputTarget::NodeProperty(group, index, 0), "", property.display(), editable, format!("prop:{name}"), cx),
            "string" => self.property_field(InputTarget::NodePropertyText(group, index), "", property.display(), editable, format!("prop:{name}"), cx),
            // A node path is typed, or a node of the tree is dropped on it: Godot makes the path relative.
            "nodepath" => self
                .property_field(InputTarget::NodePropertyText(group, index), "", property.display(), editable, format!("prop:{name}"), cx)
                .when(editable, |field| {
                    field
                        .drag_over::<crate::SceneRowDrag>(|style, _, _, _| style.border_color(rgb(theme::get().accent)).bg(rgb(theme::get().selected)))
                        .on_drop(cx.listener(move |this, drag: &crate::SceneRowDrag, _, cx| {
                            if let Err(error) = this.edit_property(&name, serde_json::json!({ "node": drag.0 })) {
                                this.refuse(error);
                            }
                            this.release_row();
                            cx.notify();
                        }))
                }),
            "color" => div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_1()
                .child(self.color_swatch(property, editable, cx))
                .child(self.property_field(InputTarget::NodePropertyText(group, index), "", property.display(), editable, format!("prop:{name}"), cx)),
            "vector2" | "vector3" | "vector4" | "rect2" => div().flex().flex_1().min_w_0().gap_1().flex_wrap().children(property.components().into_iter().enumerate().map(|(component, value)| {
                self.number_field(
                    property,
                    component,
                    InputTarget::NodeProperty(group, index, component),
                    (if property.kind == "rect2" { ["X", "Y", "L", "H"] } else { ["X", "Y", "Z", "W"] })[component.min(3)],
                    property.typed(value),
                    editable,
                    format!("prop:{name}:{component}"),
                    cx,
                )
                // They take more lines before a number is cut.
                .min_w(px(number_room(property).max(if property.components().len() == 4 { 46. } else { 36. })))
            })),
            _ => {
                let text = property.display();
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(px(theme::field().1))
                    .text_color(rgb(if property.droppable { theme::get().muted } else { theme::get().disabled }))
                    .children(self.property_point(format!("prop:{name}"), cx))
                    .child(div().id(format!("text-{name}")).tooltip(theme::hint(text.clone())).child(Fit::new(text).or_cut()))
            }
        }
    }

    pub(crate) fn property_field(
        &self,
        target: InputTarget,
        label: &'static str,
        value: String,
        editable: bool,
        point: String,
        cx: &mut Context<Self>,
    ) -> Div {
        let input = self.number_input.as_ref().filter(|input| input.target == target);
        let caption = match input {
            Some(input) if input.select_all => input.text.clone(),
            Some(input) => format!("{}▏", input.text),
            None => value.clone(),
        };
        div()
            .relative()
            .flex_1()
            .min_w(px(36.))
            .h(px(theme::field().0))
            .flex()
            .items_center()
            .gap_1()
            .px_1()
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(if input.is_some() { theme::get().accent } else { theme::get().border }))
            .bg(rgb(if input.is_some_and(|input| input.select_all) { theme::get().selected } else { theme::get().field }))
            .text_size(px(theme::field().1))
            .text_color(rgb(if editable { theme::get().text } else { theme::get().disabled }))
            .when(editable, |field| field.cursor_pointer().hover(|style| style.bg(rgb(theme::get().control))))
            .children(self.property_point(point, cx))
            .children((!label.is_empty()).then(|| div().flex_none().text_color(rgb(theme::get().muted)).child(label)))
            .child(div().flex_1().min_w_0().truncate().child(caption))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if editable {
                        this.number_input = Some(NumberInput { target, text: value.clone(), select_all: true });
                        this.status = "Entrée pour valider · Échap pour annuler".into();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                }),
            )
    }
}

/// Where a control of the inspector is. Like a user, scrolls until it is in view.
pub(crate) fn shown_point(entity: &gpui::WeakEntity<Workbench>, name: &str, window: &mut gpui::Window, cx: &mut gpui::App) -> Point<Pixels> {
    // Godot's interface has no class to open, but sections in each class: they all open.
    // Its classes stay in place under a click.
    let godot = theme::godot_style();
    let category = name.strip_prefix("group:").filter(|_| godot).map(|class| format!("category:{class}"));
    let name = category.as_deref().unwrap_or(name);
    if godot {
        entity.update(cx, |this, _| this.open_sections()).unwrap();
    }
    for _ in 0..2 {
        window.draw(cx).clear(cx);
        let (at, pane) = entity
            .update(cx, |this, _| {
                let points = &this.properties.verify_points;
                (*points.get(name).or_else(|| this.test.points.get(name)).unwrap_or_else(|| panic!("{name} was not drawn")), this.inspector_pane)
            })
            .unwrap();
        // Below the panel's title, with room to spare: a control at the very edge may sit under it.
        // Godot's interface has the filter there too.
        let (top, bottom) = (pane.origin.y + px(if godot { 104. } else { 56. }), pane.origin.y + pane.size.height - px(20.));
        if at.y >= top && at.y <= bottom {
            return at;
        }
        entity
            .update(cx, |this, _| {
                let offset = this.properties.scroll.offset();
                let shift = if at.y > bottom { bottom - at.y } else { top - at.y };
                this.properties.scroll.set_offset(gpui::point(offset.x, offset.y + shift));
            })
            .unwrap();
    }
    panic!("{name} stays out of view");
}

/// Runs one step of the properties test with real clicks and typing.
pub(super) fn verify_step(step: &str, entity: &gpui::WeakEntity<Workbench>, window: &mut gpui::Window, cx: &mut gpui::App) {
    use crate::{TestInput, run_test_input};
    let point = |name: &str, window: &mut gpui::Window, cx: &mut gpui::App| shown_point(entity, name, window, cx);
    match step {
        "cast-off" | "cast-on" => {
            if step == "cast-off" {
                // The class opens like a Godot inspector section.
                let open = entity.update(cx, |this, _| this.properties.open.contains("GeometryInstance3D")).unwrap();
                if !open {
                    run_test_input(TestInput::Click(point("group:GeometryInstance3D", window, cx)), window, cx);
                }
            }
            let at = point("prop:cast_shadow", window, cx);
            run_test_input(TestInput::Click(at), window, cx);
            entity
                .update(cx, |this, _| {
                    assert_eq!(
                        this.properties.choosing.as_deref(),
                        Some("cast_shadow"),
                        "the click at {at:?} did not open the choices (inspector {:?})",
                        this.inspector_pane
                    )
                })
                .unwrap();
            let option = if step == "cast-off" { "option:cast_shadow:0" } else { "option:cast_shadow:1" };
            run_test_input(TestInput::Click(point(option, window, cx)), window, cx);
        }
        "margin" | "margin-revert" | "margin-zero" | "speed" => {
            if step == "margin" {
                let open = entity.update(cx, |this, _| this.properties.open.contains("GeometryInstance3D")).unwrap();
                if !open {
                    run_test_input(TestInput::Click(point("group:GeometryInstance3D", window, cx)), window, cx);
                }
            }
            let (name, text) = match step {
                "margin" => ("prop:extra_cull_margin", "2,5"),
                "margin-revert" | "margin-zero" => ("prop:extra_cull_margin", "0"),
                _ => ("prop:speed", "3,5"),
            };
            run_test_input(TestInput::Click(point(name, window, cx)), window, cx);
            crate::test_text(text, window, cx);
            crate::test_key("enter", window, cx);
        }
        "inherit-create" => {
            entity.update(cx, |this, cx| {
                this.reveal_panel(crate::layout::Panel::Files, cx);
                this.files.open_folder(std::path::Path::new("coin"));
            }).unwrap();
            window.draw(cx).clear(cx);
            let scene = entity.update(cx, |this, _| this.files.verify_instance.unwrap()).unwrap();
            run_test_input(TestInput::Click(scene), window, cx);
            window.draw(cx).clear(cx);
            let action = entity.update(cx, |this, _| this.files.verify_inherit_action.unwrap()).unwrap();
            run_test_input(TestInput::Click(action), window, cx);
            return;
        }
        "inherit-name" => {
            crate::test_text("workbench_inherited.tscn", window, cx);
            crate::test_key("enter", window, cx);
            entity.update(cx, |this, _| assert!(this.pending_reload.is_some(), "{}", this.status)).unwrap();
            return;
        }
        "instance-drop" | "instance-tree-drop" => {
            let tree = step == "instance-tree-drop";
            entity.update(cx, |this, _| this.files.open_folder(std::path::Path::new("coin"))).unwrap();
            window.draw(cx).clear(cx);
            let (start, end) = entity
                .update(cx, |this, _| {
                    let end = if tree { this.test.scene_row.expect("ExtraFloor1 was not drawn") } else { this.view.center() };
                    (this.files.verify_instance.expect("coin.tscn was not drawn"), end)
                })
                .unwrap();
            run_test_input(TestInput::BoxPreview { start, end }, window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Release(end), window, cx);
            entity
                .update(cx, |this, _| {
                    let pending = if tree { this.pending_tree_instance.is_some() } else { this.pending_instance.is_some() };
                    assert!(pending, "the drop did not place an instance: {}", this.status);
                })
                .unwrap();
            return;
        }
        "target-type" | "waypoints-size" | "waypoint-y" | "tag" | "stats-key" | "stats-value" | "gardes-size" | "grille-value" | "points-key" => {
            let (name, text) = match step {
                "gardes-size" => ("prop:gardes›#size", "2"),
                "grille-value" => ("prop:grille›0›1", "5"),
                "points-key" => ("prop:points›#new", "Vector2i(1, 2)"),
                "target-type" => ("prop:target", "../Reflection1"),
                "waypoints-size" => ("prop:waypoints›#size", "2"),
                "waypoint-y" => ("prop:waypoints›1:1", "3"),
                "stats-key" => ("prop:stats›#new", "vie"),
                "stats-value" => ("prop:stats›@0", "3"),
                _ => ("prop:tags›0", "pont"),
            };
            run_test_input(TestInput::Click(point(name, window, cx)), window, cx);
            crate::test_text(text, window, cx);
            crate::test_key("enter", window, cx);
            entity
                .update(cx, |this, _| assert!(this.properties.pending_edit.is_some(), "{step} sent no edit: {}", this.status))
                .unwrap();
            return;
        }
        "gardes-open" => {
            // Close the open collections first, so the next rows fit in the inspector.
            for name in ["res:waypoints", "res:tags", "res:stats"] {
                run_test_input(TestInput::Click(point(name, window, cx)), window, cx);
            }
            run_test_input(TestInput::Click(point("res:gardes", window, cx)), window, cx);
            return;
        }
        "waypoints-open" | "tags-open" | "stats-open" | "waypoint-remove" | "grille-open" | "grille-inner-open" | "points-open" => {
            let name = match step {
                "grille-open" => "res:grille",
                "grille-inner-open" => "res:grille›0",
                "points-open" => "res:points",
                "waypoints-open" => "res:waypoints",
                "tags-open" => "res:tags",
                "stats-open" => "res:stats",
                _ => "remove:waypoints›0",
            };
            run_test_input(TestInput::Click(point(name, window, cx)), window, cx);
            return;
        }
        "material-file" | "texture-file" | "file-texture" => {
            // Drag a file from Fichiers onto a resource slot, with real mouse events.
            let (folder, file, field) = match step {
                "material-file" => ("coin", "coin_material.tres", "prop:material_override"),
                "texture-file" => ("stage", "tiles_albedo.webp", "prop:material_override›albedo_texture"),
                _ => ("stage", "tiles_rough.webp", "prop:material_override›roughness_texture"),
            };
            if step == "material-file" {
                let open = entity.update(cx, |this, _| this.properties.open.contains("GeometryInstance3D")).unwrap();
                if !open {
                    run_test_input(TestInput::Click(point("group:GeometryInstance3D", window, cx)), window, cx);
                }
            }
            entity.update(cx, |this, _| this.files.open_folder(std::path::Path::new(folder))).unwrap();
            let end = point(field, window, cx);
            window.draw(cx).clear(cx);
            // Like a user, scroll the folder to the file.
            let file = &crate::files::test_entry(entity, file, cx);
            crate::files::scroll_to_test_file(entity, file, window, cx);
            let start = entity
                .update(cx, |this, _| *this.files.verify_files.get(file).unwrap_or_else(|| panic!("{file} was not drawn")))
                .unwrap();
            run_test_input(TestInput::BoxPreview { start, end }, window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Release(end), window, cx);
            entity
                .update(cx, |this, _| assert!(this.properties.pending_edit.is_some(), "the drop sent no edit: {}", this.status))
                .unwrap();
            return;
        }
        "material-save" => {
            run_test_input(TestInput::Click(point("save:material_override", window, cx)), window, cx);
            let file = entity.update(cx, |this, _| this.number_input.as_ref().map(|input| input.text.clone())).unwrap();
            assert_eq!(file.as_deref(), Some("stage/new_standard_material_3d.tres"), "Enregistrer… offers Godot's own name");
            crate::test_text("stage/floor_material.tres", window, cx);
            crate::test_key("enter", window, cx);
            entity
                .update(cx, |this, _| assert!(this.properties.pending_edit.is_some(), "the save sent no request: {}", this.status))
                .unwrap();
            return;
        }
        "surface-unique" => {
            run_test_input(TestInput::Click(point("unique:material_overlay", window, cx)), window, cx);
            entity.update(cx, |this, _| assert!(this.busy(), "Unique staged no edit: {}", this.status)).unwrap();
            return;
        }
        "material-clear" => {
            run_test_input(TestInput::Click(point("clear:material_override", window, cx)), window, cx);
            return;
        }
        "skeleton-drop" | "cible-drop" | "gardes-drop" => {
            // Drag a node from the scene tree onto a path field, with real mouse events.
            let (field, row) = match step {
                "skeleton-drop" => ("prop:skeleton", "row:Reflection2"),
                "cible-drop" => ("prop:cible", "row:GridMap"),
                _ => ("prop:gardes›1", "row:GridMap"),
            };
            let end = point(field, window, cx);
            let start = entity
                .update(cx, |this, _| *this.test.points.get(row).unwrap_or_else(|| panic!("{row} was not drawn")))
                .unwrap();
            run_test_input(TestInput::BoxPreview { start, end }, window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Release(end), window, cx);
            entity
                .update(cx, |this, _| assert!(this.properties.pending_edit.is_some(), "the drop sent no edit: {}", this.status))
                .unwrap();
            return;
        }
        "pickable-on" | "pickable-off" => {
            let open = entity.update(cx, |this, _| this.properties.open.contains("CollisionObject3D")).unwrap();
            if !open {
                run_test_input(TestInput::Click(point("group:CollisionObject3D", window, cx)), window, cx);
            }
            run_test_input(TestInput::Click(point("prop:input_ray_pickable", window, cx)), window, cx);
        }
        "material-new" => {
            let open = entity.update(cx, |this, _| this.properties.open.contains("GeometryInstance3D")).unwrap();
            if !open {
                run_test_input(TestInput::Click(point("group:GeometryInstance3D", window, cx)), window, cx);
            }
            run_test_input(TestInput::Click(point("prop:material_override", window, cx)), window, cx);
            let choosing = entity.update(cx, |this, _| this.properties.choosing.clone()).unwrap();
            assert_eq!(choosing.as_deref(), Some("material_override"), "Nouveau did not list the classes");
            run_test_input(TestInput::Click(point("new:material_override:StandardMaterial3D", window, cx)), window, cx);
        }
        "file-new" => {
            run_test_input(TestInput::Click(point("prop:material_override›next_pass", window, cx)), window, cx);
            let choosing = entity.update(cx, |this, _| this.properties.choosing.clone()).unwrap();
            assert_eq!(choosing.as_deref(), Some("material_override›next_pass"), "Nouveau did not list the classes");
            run_test_input(TestInput::Click(point("new:material_override›next_pass:StandardMaterial3D", window, cx)), window, cx);
        }
        "albedo" | "metallic" => {
            let (name, text) = if step == "albedo" { ("prop:material_override›albedo_color", "#FF0000") } else { ("prop:material_override›metallic", "0,5") };
            run_test_input(TestInput::Click(point(name, window, cx)), window, cx);
            crate::test_text(text, window, cx);
            crate::test_key("enter", window, cx);
        }
        "mood-angry" | "mood-calm" => {
            run_test_input(TestInput::Click(point("prop:mood", window, cx)), window, cx);
            let option = if step == "mood-angry" { "option:mood:1" } else { "option:mood:0" };
            run_test_input(TestInput::Click(point(option, window, cx)), window, cx);
        }
        step => panic!("unknown properties step {step}"),
    }
    entity
        .update(cx, |this, _| assert!(this.properties.pending_edit.is_some(), "{step} sent no edit: {}", this.status))
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property(kind: &str, value: serde_json::Value) -> NodeProperty {
        NodeProperty {
            name: "p".into(),
            label: "P".into(),
            group: String::new(),
            kind: kind.into(),
            value,
            text: String::new(),
            options: vec![EnumOption { label: "Off".into(), value: 0 }, EnumOption { label: "On".into(), value: 1 }],
            editable: true,
            embedded: false,
            choices: Vec::new(),
            children: Vec::new(),
            removable: false,
            movable: false,
            droppable: false,
            resource_id: String::new(),
            file: String::new(),
            script: String::new(),
            shader_type: String::new(),
            ramp: None,
            range: None,
            layers: String::new(),
            opaque: false,
            advanced: false,
            revert: None,
        }
    }

    #[test]
    fn opens_embedded_resources_in_place() {
        let mut color = property("color", serde_json::json!([1, 0, 0, 1]));
        color.name = "material_override›albedo_color".into();
        let mut material = property("resource", serde_json::Value::Null);
        material.name = "material_override".into();
        material.embedded = true;
        material.children = vec![color];
        let properties = vec![material, property("float", serde_json::json!(1))];
        let mut rows = Vec::new();
        flatten(&properties, 0, &HashSet::new(), &Default::default(), &mut rows);
        assert_eq!(rows.iter().map(|(depth, row)| (*depth, row.name.as_str())).collect::<Vec<_>>(), [(0, "material_override"), (0, "p")]);
        let mut rows = Vec::new();
        flatten(&properties, 0, &HashSet::from(["material_override".to_owned()]), &Default::default(), &mut rows);
        assert_eq!(
            rows.iter().map(|(depth, row)| (*depth, row.name.as_str())).collect::<Vec<_>>(),
            [(0, "material_override"), (1, "material_override›albedo_color"), (0, "p")]
        );
    }

    #[test]
    fn shows_and_parses_inspector_values() {
        assert_eq!(property("float", serde_json::json!(2.5)).display(), "2.5");
        assert_eq!(property("float", serde_json::json!(-0.0001)).display(), "0");
        assert_eq!(property("enum", serde_json::json!(1)).display(), "On");
        assert_eq!(property("color", serde_json::json!([1.0, 0.5, 0.0, 1.0])).display(), "#FF8000");
        assert_eq!(property("vector3", serde_json::json!([1.0, 2.0, 3.25])).display(), "1 ; 2 ; 3.25");
        assert_eq!(property("float", serde_json::json!(0.0)).parse(0, "2,5"), Ok(serde_json::json!(2.5)));
        assert_eq!(property("int", serde_json::json!(0)).parse(0, "3.6"), Ok(serde_json::json!(4)));
        assert_eq!(
            property("vector3", serde_json::json!([1.0, 2.0, 3.0])).parse(1, "-4"),
            Ok(serde_json::json!([1.0, -4.0, 3.0]))
        );
        assert_eq!(
            property("color", serde_json::json!([0.0, 0.0, 0.0, 0.5])).parse(0, "#FF0000"),
            Ok(serde_json::json!([1.0, 0.0, 0.0, 0.5]))
        );
        assert!(property("float", serde_json::json!(0.0)).parse(0, "abc").is_err());
        assert!(property("other", serde_json::Value::Null).parse(0, "1").is_err());
        let mut angle = property("float", serde_json::json!(std::f64::consts::FRAC_PI_4));
        let quarter = std::f64::consts::FRAC_PI_2;
        angle.range = Some(NumberRange { min: -quarter, max: quarter, step: 0.01, less: false, greater: false, slider: false, pixel: 0.01, degrees: true });
        assert_eq!(angle.display(), "45°");
        assert_eq!(angle.parse(0, "45°*2/3"), Ok(serde_json::json!(30f64.to_radians())));
        assert_eq!(angle.parse(0, "120"), Ok(serde_json::json!(quarter)), "the bounds are in radians");
        assert_eq!(property("nodepath", serde_json::json!("../GridMap")).display(), "../GridMap");
        assert_eq!(property("nodepath", serde_json::json!("")).parse(0, " ../Reflection1 "), Ok(serde_json::json!("../Reflection1")));
    }

    #[test]
    fn names_a_new_resource_file_like_godot() {
        assert_eq!(default_resource_file("stage/stage.tscn", "StandardMaterial3D"), "stage/new_standard_material_3d.tres");
        assert_eq!(default_resource_file("main.tscn", "BoxMesh"), "new_box_mesh.tres");
    }

    #[test]
    fn opens_arrays_with_their_size_first() {
        let mut size = property("int", serde_json::json!(1));
        size.name = "waypoints›#size".into();
        let mut first = property("vector3", serde_json::json!([0.0, 0.0, 0.0]));
        first.name = "waypoints›0".into();
        let mut array = property("array", serde_json::Value::Null);
        array.name = "waypoints".into();
        array.text = "Array[Vector3] (1)".into();
        array.children = vec![size, first];
        assert!(array.opens() && array.display() == "Array[Vector3] (1)");
        let properties = vec![array];
        let mut rows = Vec::new();
        flatten(&properties, 0, &HashSet::from(["waypoints".to_owned()]), &Default::default(), &mut rows);
        assert_eq!(
            rows.iter().map(|(depth, row)| (*depth, row.name.as_str())).collect::<Vec<_>>(),
            [(0, "waypoints"), (1, "waypoints›#size"), (1, "waypoints›0")]
        );
    }
}
