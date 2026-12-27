//! The Audio panel: the buses of the project, as Godot's Audio dock shows them.
//! Godot's own AudioServer applies each gesture in the preview and writes the
//! layout file; the editor saves it at once, as Godot does, and keeps its own
//! undo history.

mod panel;

use crate::commands::Command;
use crate::inspector::{InputTarget, NumberInput};
use crate::layout::Panel;
use crate::properties::{NodeProperty, flatten};
use crate::{Workbench, project::text};
use crate::system::PathText as _;
use gpui::{Bounds, Pixels, Point, ScrollHandle, px};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The names of an effect's settings, among those of the inspector's properties.
pub(crate) const PREFIX: &str = "audio:";
/// The inspector section that stands for the effect shown.
pub(crate) const AUDIO: usize = usize::MAX - 3;
const SETTING: &str = "audio/buses/default_bus_layout";
/// The volumes of Godot's slider.
pub(crate) const LOUDEST: f64 = 6.02;
const SILENT: f64 = -80.;

/// The text fields of the panel, with their bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Name(usize),
    Volume(usize),
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Effect {
    pub(crate) name: String,
    class: String,
    pub(crate) enabled: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Bus {
    pub(crate) name: String,
    pub(crate) volume: f64,
    solo: bool,
    mute: bool,
    bypass: bool,
    pub(crate) send: String,
    pub(crate) effects: Vec<Effect>,
}

/// Godot's answer: the buses, and the file to write after a gesture.
#[derive(Deserialize)]
pub(crate) struct AudioBuses {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    buses: Vec<Bus>,
    #[serde(default)]
    classes: Vec<String>,
    #[serde(default)]
    properties: Vec<NodeProperty>,
}

/// What the meters show. Godot sends it while the panel is open and a level moves.
#[derive(Deserialize)]
pub(crate) struct AudioLevels {
    pub(crate) levels: Vec<Vec<Channel>>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Channel {
    /// It plays something: the meter has its bright colors.
    active: bool,
    /// The level and the mark that stays, from 0 to 1.
    pub(crate) left: [f32; 2],
    right: [f32; 2],
}

/// The menus of the panel, by the bus and the effect they are for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Menu {
    Layout,
    Bus(usize),
    Effect(usize, usize),
    AddEffect(usize),
    Send(usize),
}

/// What an entry of these menus does.
#[derive(Clone, Debug)]
enum Choice {
    NewLayout,
    LoadLayout,
    DefaultLayout,
    SaveLayoutAs,
    TypeVolume(usize),
    Edit(&'static str, usize, Value),
}

/// The bus dragged by its strip, and an effect dragged by its row.
#[derive(Clone, Copy)]
struct BusDrag(usize);
#[derive(Clone, Copy)]
struct EffectDrag(usize, usize);

/// An effect, by its bus and its place.
type Place = (usize, usize);

/// The file before and after a gesture. It may not exist yet.
type Step = (Option<String>, Option<String>);

#[derive(Default)]
pub struct Audio {
    listed: bool,
    pending: Option<u64>,
    error: Option<String>,
    /// The layout file, from the project's folder.
    file: PathBuf,
    /// The one opened in place of the project's own.
    opened: Option<PathBuf>,
    /// Its text when the gesture started, and the effect shown after it.
    editing: (Option<String>, Option<Place>),
    pub(crate) buses: Vec<Bus>,
    classes: Vec<String>,
    /// The effect the inspector shows, and the nodes that were selected then.
    pub(crate) chosen: Option<Place>,
    selected: Vec<String>,
    properties: Vec<NodeProperty>,
    menu: Option<(Menu, Point<Pixels>)>,
    /// The bus of the last click, and its effect: Duplicate and Delete are for them.
    focus: Option<(usize, Option<usize>)>,
    dragged: Option<usize>,
    pub(crate) levels: Vec<Vec<Channel>>,
    watched: bool,
    pane: Bounds<Pixels>,
    /// The slider under the pointer: its bus and its volume.
    fader: Option<(usize, f64)>,
    faders: HashMap<usize, Bounds<Pixels>>,
    past: Vec<Step>,
    future: Vec<Step>,
    /// The last click was in the panel: undo is the panel's.
    active: bool,
    scroll: ScrollHandle,
    /// The file of the test, before it undoes everything.
    pub(crate) kept: String,
}

/// Where a volume is on Godot's slider, from 0 to 1 (`_scaled_db_to_normalized_volume`).
fn height_of(volume: f64) -> f64 {
    let height = if volume > -2.88 {
        (volume + 16.2) / 22.22
    } else if volume < -38.602 {
        (volume + 80.) / 830.72
    } else {
        1. - (-volume / 45.).cbrt()
    };
    height.clamp(0., 1.)
}

/// The volume at a height of Godot's slider (`_normalized_volume_to_scaled_db`).
fn volume_at(height: f64) -> f64 {
    if height > 0.6 {
        22.22 * height - 16.2
    } else if height < 0.05 {
        830.72 * height - 80.
    } else {
        45. * (height - 1.).powi(3)
    }
}

/// `-6.25`, without the digits a file adds to a decimal.
/// The volume as Godot's tooltip writes it.
fn decibels(volume: f64) -> String {
    if volume.abs() < 0.05 { "0.0 dB".into() } else { format!("{volume:+.1} dB") }
}

fn shown_volume(volume: f64) -> String {
    let volume = (volume * 100.).round() / 100.;
    format!("{}", if volume == 0. { 0. } else { volume })
}

/// Where the effect at `chosen` is after a gesture on a bus and one of its effects.
fn follow(chosen: Option<Place>, op: &str, from: Place, to: Place) -> Option<Place> {
    let (on, at) = chosen?;
    let (bus, effect) = from;
    // What was after the moved one steps back, then what is after its new place steps aside.
    let moved = |place: usize, from: usize, to: usize| {
        if place == from {
            return to;
        }
        let left = if place > from { place - 1 } else { place };
        if left >= to { left + 1 } else { left }
    };
    match op {
        "remove" if on == bus => None,
        "remove" if on > bus => Some((on - 1, at)),
        "duplicate" if on > bus => Some((on + 1, at)),
        "move" => Some((moved(on, bus, to.1), at)),
        // A bus alone, without an effect.
        _ if at == usize::MAX => chosen,
        "effect_remove" if on == bus && at == effect => None,
        "effect_remove" if on == bus && at > effect => Some((on, at - 1)),
        "effect_move" if (on, at) == from => Some(to),
        "effect_move" => {
            let left = if on == bus && at > effect { at - 1 } else { at };
            Some((on, if on == to.0 && left >= to.1 { left + 1 } else { left }))
        }
        _ => chosen,
    }
}

impl Audio {
    pub(crate) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub(crate) fn close_menu(&mut self) {
        self.menu = None;
    }

    /// Godot stopped before it answered, or the file changed.
    pub(crate) fn ask_again(&mut self) {
        self.pending = None;
        self.listed = false;
        self.fader = None;
        self.watched = false;
    }

    pub(crate) fn leave(&mut self) {
        self.active = false;
        self.menu = None;
    }

    pub(crate) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn properties(&self) -> impl Iterator<Item = &NodeProperty> {
        self.properties.iter()
    }

    fn effect(&self) -> Option<(&Bus, &Effect)> {
        let (bus, effect) = self.chosen?;
        let bus = self.buses.get(bus)?;
        Some((bus, bus.effects.get(effect)?))
    }

    fn receive(&mut self, buses: Vec<Bus>, classes: Vec<String>, properties: Vec<NodeProperty>) {
        self.buses = buses;
        self.classes = classes;
        self.properties = properties;
        if self.effect().is_none() {
            self.chosen = None;
        }
    }

    /// Scrolls to a bus, and where its slider is, for the tests.
    pub(crate) fn show_bus(&self, bus: usize) {
        self.scroll.scroll_to_item(bus);
    }

    /// Scrolls the panel until a point of it shows. False when it did.
    pub(crate) fn scroll_to(&self, at: Option<Point<Pixels>>) -> bool {
        let Some(at) = at else { return false };
        let (top, bottom) = (self.pane.top() + px(50.), self.pane.bottom() - px(20.));
        let into = |at: Pixels, start: Pixels, end: Pixels| if at > end { end - at } else { (start - at).max(px(0.)) };
        let by = gpui::point(into(at.x, self.pane.left() + px(12.), self.pane.right() - px(12.)), into(at.y, top, bottom));
        if self.menu.is_some() || by == Point::default() {
            return false;
        }
        self.scroll.set_offset(self.scroll.offset() + by);
        true
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    pub(crate) fn fader_of(&self, bus: usize) -> Bounds<Pixels> {
        self.faders[&bus]
    }

    fn volume(&self, bus: usize) -> f64 {
        match self.fader {
            Some((dragged, volume)) if dragged == bus => volume,
            _ => self.buses.get(bus).map_or(0., |bus| bus.volume),
        }
    }
}

/// The layout with this identifier in its first line.
fn with_uid(text: &str, uid: &str) -> String {
    let rest = text.split_once('\n').map_or("", |(_, rest)| rest);
    let rest = if rest.starts_with('\n') { rest.to_owned() } else { format!("\n{rest}") };
    format!("[gd_resource type=\"AudioBusLayout\" format=3 uid=\"{uid}\"]\n{rest}")
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Impossible de lire {}. {error}", path.slashed())),
    }
}

fn write(path: &Path, text: Option<&str>) -> std::io::Result<()> {
    match text {
        Some(text) => {
            std::fs::create_dir_all(path.parent().unwrap_or(path))?;
            std::fs::write(path, text)
        }
        None => std::fs::remove_file(path),
    }
}

impl Workbench {
    /// The file the project names for its buses, Godot's own name by default.
    fn bus_layout_file(&self) -> Result<PathBuf, String> {
        if let Some(opened) = self.audio.opened.as_ref().filter(|file| self.files.root().join(file).is_file()) {
            return Ok(opened.clone());
        }
        let root = self.files.root();
        let project = std::fs::read_to_string(root.join("project.godot")).map_err(|error| format!("Impossible de lire project.godot. {error}"))?;
        let named = text::value(&project, SETTING).map(|value| value.trim().trim_matches('"')).filter(|value| !value.is_empty());
        let named = named.unwrap_or("res://default_bus_layout.tres");
        let relative = if named.starts_with("uid://") {
            crate::relocate::ids(root, Path::new("")).into_iter().find(|(uid, _)| uid == named).map(|(_, file)| file)
        } else {
            named.strip_prefix("res://").map(PathBuf::from)
        };
        let relative = relative.filter(|file| file.components().all(|part| matches!(part, std::path::Component::Normal(_))));
        relative.ok_or_else(|| format!("Le fichier des bus audio est introuvable : {named}"))
    }

    /// Lists the buses when the panel shows, and forgets them when it goes.
    pub(crate) fn follow_audio(&mut self) {
        if !self.panel_shown(Panel::Audio) {
            self.audio.listed = false;
            self.audio.chosen = None;
            self.audio.menu = None;
            if self.audio.watched {
                self.audio.watched = false;
                self.audio.levels.clear();
                self.send("audio_watch 0");
            }
            return;
        }
        // Another node takes the inspector back, as in Godot.
        if self.audio.chosen.is_some() && self.audio.selected != *self.selected_paths {
            self.audio.chosen = None;
        }
        if !self.audio.listed && self.audio.pending.is_none() && self.properties.pending_edit.is_none() {
            self.list_buses();
        }
        if !self.audio.watched && self.audio.pending.is_some() {
            self.audio.watched = true;
            self.send("audio_watch 1");
        }
    }

    /// Opens another layout file, without making it the project's own.
    pub(crate) fn open_bus_layout(&mut self, file: &Path) -> Result<(), String> {
        let text = read(&self.files.root().join(file))?.unwrap_or_default();
        if !text.lines().next().is_some_and(|line| line.starts_with("[gd_resource") && line.contains("type=\"AudioBusLayout\"")) {
            return Err(format!("{} n’est pas une disposition de bus audio.", file.slashed()));
        }
        self.audio.opened = Some(file.to_path_buf());
        self.audio.chosen = None;
        self.audio.focus = None;
        self.audio.listed = false;
        Ok(())
    }

    /// Writes the buses shown, or Master alone, in a new file, then opens it.
    pub(crate) fn save_bus_layout(&mut self, file: &Path, empty: bool) -> Result<(), String> {
        if file.extension().is_none_or(|extension| extension != "tres") {
            return Err("Le nom doit finir par .tres.".into());
        }
        if self.audio.file == file && !empty {
            return Ok(());
        }
        let text = if empty { None } else { read(&self.files.root().join(&self.audio.file))? };
        let uid = crate::projects::new_uid();
        let text = with_uid(text.as_deref().unwrap_or("\n\n[resource]\n"), &uid);
        for root in [self.files.root().to_path_buf(), self.preview.clone()] {
            write(&root.join(file), Some(&text)).map_err(|error| format!("Impossible d’écrire {}. {error}", file.slashed()))?;
        }
        self.revival.register(&uid, &format!("res://{}", file.slashed()));
        self.files.refresh();
        self.open_bus_layout(file)?;
        self.status = format!("{} enregistré.", file.slashed());
        Ok(())
    }

    /// Asks for a layout file with the window of macOS.
    fn ask_bus_layout(&mut self, choice: Choice, cx: &mut gpui::Context<Self>) {
        let shown = self.files.root().join(&self.audio.file);
        let folder = shown.parent().unwrap_or(self.files.root()).to_path_buf();
        let new = matches!(choice, Choice::NewLayout);
        let load = matches!(choice, Choice::LoadLayout);
        let (one, several) = if load {
            (None, Some(cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Ouvrir".into()) })))
        } else {
            let name = if new { Some("new_bus_layout.tres") } else { shown.file_name().and_then(|name| name.to_str()) };
            (Some(cx.prompt_for_new_path(&folder, name)), None)
        };
        cx.spawn(async move |entity, cx| {
            let path = match (one, several) {
                (Some(answer), _) => answer.await.ok().and_then(Result::ok).flatten(),
                (_, Some(answer)) => answer.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next()),
                _ => None,
            };
            let Some(path) = path else { return };
            let _ = entity.update(cx, |this, cx| {
                let result = match path.strip_prefix(this.files.root()) {
                    Ok(file) if load => this.open_bus_layout(file),
                    Ok(file) => this.save_bus_layout(file, new),
                    Err(_) => Err("Choisissez un fichier du projet.".into()),
                };
                if let Err(error) = result {
                    this.status = error;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs an entry of the panel's menus.
    fn choose_audio(&mut self, choice: Choice, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        self.audio.menu = None;
        match choice {
            Choice::NewLayout | Choice::LoadLayout | Choice::SaveLayoutAs => self.ask_bus_layout(choice, cx),
            Choice::DefaultLayout => {
                self.audio.opened = None;
                self.audio.chosen = None;
                self.audio.listed = false;
            }
            Choice::TypeVolume(bus) => self.type_volume(bus, window, cx),
            Choice::Edit(op, bus, more) => {
                if let Err(error) = self.edit_bus(op, bus, more) {
                    self.status = error;
                }
            }
        }
    }

    fn type_volume(&mut self, bus: usize, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        self.audio.fader = None;
        let text = shown_volume(self.audio.volume(bus));
        self.number_input = Some(NumberInput { target: InputTarget::Audio(Field::Volume(bus)), text, select_all: true });
        self.status = "Volume en décibels · Entrée pour valider · Échap pour annuler".into();
        window.focus(&self.focus, cx);
    }

    /// Duplicate and Delete, for the bus or the effect of the last click.
    pub(crate) fn audio_command(&mut self, command: Command) {
        let result = match (command, self.audio.focus) {
            (Command::Duplicate, Some((bus, _))) => self.edit_bus("duplicate", bus, json!({})),
            (_, Some((bus, Some(effect)))) => self.edit_bus("effect_remove", bus, json!({ "effect": effect })),
            (_, Some((bus, None))) => self.edit_bus("remove", bus, json!({})),
            (_, None) => Err("Cliquez d’abord sur un bus ou un effet.".into()),
        };
        if let Err(error) = result {
            self.status = error;
        }
    }

    /// Drops a bus before another one, or at the end.
    fn drop_bus(&mut self, bus: usize, before: usize) {
        let to = if before > bus { before - 1 } else { before };
        self.audio.dragged = None;
        if to != bus && let Err(error) = self.edit_bus("move", bus, json!({ "to": to })) {
            self.status = error;
        }
    }

    /// Drops an effect before a place of a bus, its own or another one.
    fn drop_effect(&mut self, from: Place, bus: usize, before: usize) {
        let to = if from.0 == bus && before > from.1 { before - 1 } else { before };
        if (bus, to) != from && let Err(error) = self.edit_bus("effect_move", from.0, json!({ "effect": from.1, "to_bus": bus, "to": to })) {
            self.status = error;
        }
    }

    fn list_buses(&mut self) {
        self.audio.listed = true;
        let found = self.bus_layout_file().and_then(|file| Ok((read(&self.files.root().join(&file))?, file)));
        match found {
            Ok((text, file)) => {
                if self.audio.file != file {
                    self.audio.past.clear();
                    self.audio.future.clear();
                    self.audio.file = file;
                }
                let payload = json!({ "text": text.unwrap_or_default(), "chosen": self.audio.chosen });
                self.audio.pending = self.ask_project("audio_buses", payload);
            }
            Err(error) => self.audio.error = Some(error),
        }
    }

    pub(crate) fn on_audio_buses(&mut self, message: AudioBuses) {
        if self.audio.pending == Some(message.request) {
            self.audio.pending = None;
            self.values.settle();
            self.audio.error = message.error;
            if self.audio.error.is_none() {
                self.audio.receive(message.buses, message.classes, message.properties);
            }
            return;
        }
        if self.properties.pending_edit != Some(message.request) {
            return;
        }
        self.properties.pending_edit = None;
        self.values.settle();
        let (before, chosen) = std::mem::take(&mut self.audio.editing);
        let result = match (message.error, message.text) {
            (Some(error), _) => Err(error),
            (None, text) => {
                // A layout written for the first time gets an identifier of its own.
                let text = if before.is_none() { text.map(|text| with_uid(&text, &crate::projects::new_uid())) } else { text };
                self.write_buses(before.as_deref(), text.as_deref()).map(|()| text)
            }
        };
        match result {
            Ok(after) => {
                if after != before {
                    self.audio.past.push((before, after));
                    self.audio.future.clear();
                }
                self.audio.chosen = chosen;
                self.audio.receive(message.buses, message.classes, message.properties);
                self.status = format!("{} enregistré.", self.audio.file.slashed());
                // A node's `bus` offers the names there are now.
                self.request_properties();
            }
            Err(error) => {
                self.status = error;
                // Godot's server goes back to what the file holds.
                self.audio.listed = false;
            }
        }
    }

    /// Writes the layout, unless another program changed it since `before`.
    fn write_buses(&mut self, before: Option<&str>, after: Option<&str>) -> Result<(), String> {
        let file = self.audio.file.clone();
        let path = self.files.root().join(&file);
        if read(&path)?.as_deref() != before {
            return Err(format!("{} a changé entre-temps. Rien n’a été écrit.", file.slashed()));
        }
        if before != after {
            write(&path, after).map_err(|error| format!("Impossible d’écrire {}. {error}", file.slashed()))?;
            let _ = write(&self.preview.join(&file), after);
            if before.is_none() || after.is_none() {
                self.files.refresh();
            }
        }
        Ok(())
    }

    /// Asks Godot for one gesture: its name, its bus, and what it needs.
    pub(crate) fn edit_bus(&mut self, op: &str, bus: usize, more: Value) -> Result<(), String> {
        if self.properties.pending_edit.is_some() || self.audio.pending.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let before = read(&self.files.root().join(&self.audio.file))?;
        let place = |name: &str| more.get(name).and_then(Value::as_i64).unwrap_or_default();
        let (from, to) = ((bus, place("effect") as usize), (place("to_bus") as usize, place("to") as usize));
        let chosen = follow(self.audio.chosen, op, from, to);
        let mut payload = json!({ "op": op, "bus": bus, "text": before.clone().unwrap_or_default(), "chosen": chosen });
        if let (Value::Object(payload), Value::Object(more)) = (&mut payload, more) {
            payload.extend(more);
        }
        self.audio.editing = (before, chosen);
        self.audio.focus = follow(self.audio.focus.map(|(bus, effect)| (bus, effect.unwrap_or(usize::MAX))), op, from, to)
            .map(|(bus, effect)| (bus, Some(effect).filter(|&effect| effect != usize::MAX)));
        self.properties.pending_edit = self.ask_project("audio_buses", payload);
        Ok(())
    }

    /// A setting of the effect the inspector shows.
    pub(crate) fn edit_effect(&mut self, name: &str, value: Value) -> Result<(), String> {
        let (bus, effect) = self.audio.chosen.ok_or("Choisissez un effet dans Audio.")?;
        self.edit_bus("effect_property", bus, json!({ "effect": effect, "property": name, "value": value }))
    }

    fn choose_effect(&mut self, place: Place, cx: &mut gpui::Context<Self>) {
        if self.properties.pending_edit.is_some() || self.audio.pending.is_some() {
            return;
        }
        self.number_input = None;
        self.audio.chosen = Some(place);
        self.audio.selected = self.selected_paths.to_vec();
        self.audio.properties.clear();
        self.audio.listed = false;
        self.properties.scroll.set_offset(Point::default());
        self.reveal_panel(Panel::Inspector, cx);
    }

    pub(crate) fn finish_audio_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        match field {
            Field::Name(bus) => {
                let name = &self.audio.buses.get(bus).ok_or("Ce bus n’existe plus.")?.name;
                if name == text.trim() { Ok(()) } else { self.edit_bus("rename", bus, json!({ "value": text.trim() })) }
            }
            Field::Volume(bus) => {
                let volume = crate::numbers::evaluate(text).ok_or("Entrez un volume en décibels, par exemple -6.")?;
                self.edit_bus("volume", bus, json!({ "value": volume.clamp(SILENT, LOUDEST) }))
            }
        }
    }

    pub(crate) fn audio_active(&self) -> bool {
        self.audio.active && self.panel_shown(Panel::Audio)
    }

    pub(crate) fn audio_history(&mut self, redo: bool) {
        if self.properties.pending_edit.is_some() || self.audio.pending.is_some() {
            return;
        }
        let steps = if redo { &mut self.audio.future } else { &mut self.audio.past };
        let Some((before, after)) = steps.pop() else {
            self.status = if redo { "Rien à rétablir dans les bus audio." } else { "Rien à annuler dans les bus audio." }.into();
            return;
        };
        let (from, to) = if redo { (&before, &after) } else { (&after, &before) };
        match self.write_buses(from.as_deref(), to.as_deref()) {
            Ok(()) => {
                self.status = if redo { "Bus audio : modification rétablie." } else { "Bus audio : modification annulée." }.into();
                let other = if redo { &mut self.audio.past } else { &mut self.audio.future };
                other.push((before, after));
            }
            Err(error) => {
                // The file is another one now: its earlier steps no longer fit.
                self.audio.past.clear();
                self.audio.future.clear();
                self.status = error;
            }
        }
        self.audio.listed = false;
    }

    pub(crate) fn effect_rows(&self) -> Vec<(usize, &NodeProperty)> {
        let mut rows = Vec::new();
        flatten(&self.audio.properties, 0, &self.properties.expanded, &self.ramps, &mut rows);
        rows
    }

    // The slider.

    fn press_fader(&mut self, bus: usize, at: Point<Pixels>, whole: bool) {
        if self.properties.pending_edit.is_none() && self.audio.pending.is_none() {
            self.audio.fader = Some((bus, self.audio.volume(bus)));
            self.move_fader(at, whole);
        }
    }

    fn move_fader(&mut self, at: Point<Pixels>, whole: bool) -> bool {
        let Some((bus, before)) = self.audio.fader else { return false };
        let Some(bounds) = self.audio.faders.get(&bus) else { return false };
        let height = 1. - f64::from((at.y - bounds.top()) / bounds.size.height.max(px(1.)));
        let volume = volume_at(height.clamp(0., 1.));
        let volume = if whole { volume.round() } else { (volume * 100.).round() / 100. };
        if volume != before {
            self.audio.fader = Some((bus, volume));
            self.send(&format!("audio_hear {}", json!({ "bus": bus, "value": volume })));
        }
        true
    }

    fn release_fader(&mut self) -> bool {
        let Some((bus, volume)) = self.audio.fader else { return false };
        let same = self.audio.buses.get(bus).is_some_and(|bus| bus.volume == volume);
        if !same && let Err(error) = self.edit_bus("volume", bus, json!({ "value": volume })) {
            self.status = error;
        }
        self.audio.fader = None;
        if let Some(bus) = self.audio.buses.get_mut(bus) {
            // Shown until Godot answers.
            bus.volume = volume;
        }
        true
    }

    /// Escape leaves the volume as it was.
    pub(crate) fn cancel_fader(&mut self) -> bool {
        if self.audio.menu.take().is_some() {
            return true;
        }
        let Some((bus, _)) = self.audio.fader.take() else { return false };
        self.send(&format!("audio_hear {}", json!({ "bus": bus, "value": self.audio.volume(bus) })));
        self.status = "Modification annulée.".into();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slider_has_the_scale_of_godot() {
        assert!((volume_at(1.) - LOUDEST).abs() < 1e-9 && volume_at(0.) == SILENT);
        for volume in [6., 0., -2., -6., -24., -38., -60., -80.] {
            assert!((volume_at(height_of(volume)) - volume).abs() < 0.2, "{volume}: {}", volume_at(height_of(volume)));
        }
        assert_eq!([0., -0.001, -6.2510104, 6.02].map(shown_volume), ["0", "0", "-6.25", "6.02"]);
    }

    #[test]
    fn the_effect_shown_follows_the_gestures() {
        let at = Some((2, 1));
        let none = (0, 0);
        assert_eq!(follow(at, "remove", (1, 0), none), Some((1, 1)));
        assert_eq!(follow(at, "remove", (2, 0), none), None);
        assert_eq!(follow(at, "duplicate", (0, 0), none), Some((3, 1)));
        assert_eq!(follow(at, "move", (2, 0), (0, 4)), Some((4, 1)));
        assert_eq!(follow(at, "move", (1, 0), (0, 3)), Some((1, 1)));
        assert_eq!(follow(at, "move", (4, 0), (0, 1)), Some((3, 1)));
        assert_eq!(follow(at, "effect_remove", (2, 0), none), Some((2, 0)));
        assert_eq!(follow(at, "effect_remove", (2, 1), none), None);
        assert_eq!(follow(at, "effect_move", (2, 1), (1, 0)), Some((1, 0)));
        assert_eq!(follow(at, "effect_move", (2, 0), (2, 1)), Some((2, 0)));
        assert_eq!(follow(at, "effect_move", (1, 0), (2, 0)), Some((2, 2)));
        assert_eq!(follow(at, "effect_move", (1, 0), (2, 2)), at);
        assert_eq!(follow(None, "remove", (2, 1), none), None);
        // A bus alone keeps its place whatever happens to its effects.
        assert_eq!(follow(Some((2, usize::MAX)), "effect_remove", (2, 0), none), Some((2, usize::MAX)));
    }

    #[test]
    fn a_new_layout_gets_its_identifier() {
        let first = "[gd_resource type=\"AudioBusLayout\" format=3 uid=\"uid://a\"]\n\n[resource]\nbus/1/name = &\"A\"\n";
        assert_eq!(with_uid(first, "uid://b"), first.replace("uid://a", "uid://b"));
        assert_eq!(with_uid("\n\n[resource]\n", "uid://b"), "[gd_resource type=\"AudioBusLayout\" format=3 uid=\"uid://b\"]\n\n[resource]\n");
        assert_eq!([0., -0.01, -6.25, 3.].map(decibels), ["0.0 dB", "0.0 dB", "-6.2 dB", "+3.0 dB"]);
    }
}
