//! The Projet panel: the settings of the project, the actions of the game and
//! its autoloads. Godot lists them from the text of `project.godot` and writes
//! each new entry; the editor changes that entry in the file at once, as
//! Godot saves its settings, and keeps its own undo history.

pub(crate) mod text;

use crate::files::{ProjectFileDrag, SceneFileDrag};
use crate::inspector::{InputTarget, NumberInput};
use crate::properties::{NodeProperty, flatten};
use crate::{Workbench, icons, layout::Panel, theme};
use gpui::{Context, Div, MouseButton, NavigationDirection, ScrollHandle, Stateful, div, prelude::*, px, rgb};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use text::Change;

/// The names of settings, among those of the inspector's properties.
pub(crate) const PREFIX: &str = "setting:";
/// The inspector section that stands for the settings shown.
pub(crate) const SETTINGS: usize = usize::MAX;
/// A search shows this many settings at most.
const FOUND: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Tab {
    #[default]
    Settings,
    Actions,
    Autoloads,
}

impl Tab {
    const ALL: [(Self, &'static str, &'static str); 3] =
        [(Self::Settings, "Réglages", "settings"), (Self::Actions, "Touches", "actions"), (Self::Autoloads, "Autoloads", "autoloads")];
}

/// The text fields of the panel, with the action of a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Search,
    NewAction,
    ActionName(usize),
    Deadzone(usize),
    AutoloadName,
    AutoloadPath,
}

#[derive(Deserialize)]
pub(crate) struct Category {
    name: String,
    section: String,
    title: String,
    properties: Vec<NodeProperty>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Action {
    pub(crate) name: String,
    /// One of Godot's own, such as ui_accept.
    builtin: bool,
    /// The file has it.
    changed: bool,
    deadzone: f64,
    pub(crate) events: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Autoload {
    pub(crate) name: String,
    pub(crate) path: String,
    /// Scripts reach it by its name.
    global: bool,
}

/// A mouse or joypad button to choose from a list.
#[derive(Clone, Deserialize)]
struct Input {
    label: String,
    event: Value,
}

/// Godot's answer: what `project.godot` holds.
#[derive(Deserialize)]
pub(crate) struct ProjectList {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    categories: Vec<Category>,
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    autoloads: Vec<Autoload>,
    #[serde(default)]
    inputs: Vec<Input>,
}

/// Godot's answer to an edit: the entries to write.
#[derive(Deserialize)]
pub(crate) struct ProjectEdit {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    changes: Vec<Change>,
    #[serde(default)]
    order: Vec<String>,
}

/// How an action waits for its next key.
struct Capture {
    action: String,
    /// The key code of a modifier that went down, which counts alone if it goes up first.
    modifier: Option<u16>,
    /// The buttons of the mouse and of a joypad are listed.
    listed: bool,
}

#[derive(Default)]
pub struct Project {
    pub(crate) tab: Tab,
    /// The list is up to date with the file, as far as the editor knows.
    listed: bool,
    pending: Option<u64>,
    error: Option<String>,
    categories: Vec<Category>,
    pub(crate) actions: Vec<Action>,
    pub(crate) autoloads: Vec<Autoload>,
    inputs: Vec<Input>,
    category: String,
    search: String,
    advanced: bool,
    /// Godot's own actions show too.
    builtin: bool,
    capture: Option<Capture>,
    autoload: (String, String),
    /// The file before and after each edit.
    past: Vec<(String, String)>,
    future: Vec<(String, String)>,
    /// The last click was in the panel: undo is the panel's.
    active: bool,
    /// The text of `project.godot` an edit started from.
    editing: String,
    /// A new action, to scroll to once Godot lists it.
    reveal: Option<String>,
    lists: ScrollHandle,
    pub(crate) rows: ScrollHandle,
}

fn plain(text: &str) -> String {
    text.to_lowercase().replace(['_', '/', '›'], " ")
}

/// `player_state.gd` gives PlayerState, as Godot names an autoload.
pub(crate) fn autoload_name(path: &str) -> String {
    let stem = Path::new(path).file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
    stem.split(|c: char| !c.is_alphanumeric())
        .flat_map(|word| {
            let mut letters = word.chars();
            letters.next().into_iter().flat_map(char::to_uppercase).chain(letters)
        })
        .collect()
}

/// The key code of the event macOS is sending: where the key is, whatever the layout prints on it.
fn key_code() -> Option<u16> {
    use objc2::{class, msg_send, runtime::AnyObject};
    // On the main thread, during a key event. Other events have no key code.
    unsafe {
        let application: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let event: *mut AnyObject = msg_send![application, currentEvent];
        if event.is_null() {
            return None;
        }
        let kind: usize = msg_send![event, type];
        matches!(kind, 10 | 12).then(|| msg_send![event, keyCode])
    }
}

impl Project {
    fn search(&self, typed: Option<&NumberInput>) -> String {
        match typed {
            Some(input) if input.target == InputTarget::Project(Field::Search) && !input.select_all => input.text.clone(),
            _ => self.search.clone(),
        }
    }

    /// Shows the settings of a category once the panel is open.
    pub(crate) fn show_category(&mut self, name: &str) {
        self.tab = Tab::Settings;
        self.search.clear();
        self.category = name.to_owned();
    }

    /// Scrolls until the whole row of an action is in view.
    fn reveal_action(&self, name: &str) {
        if let Some(index) = self.actions.iter().filter(|action| self.shows(action)).position(|action| action.name == name) {
            self.rows.scroll_to_item(index);
        }
    }

    fn shows(&self, action: &Action) -> bool {
        !action.builtin || action.changed || self.builtin
    }

    fn visible(&self, property: &NodeProperty) -> bool {
        self.advanced || !property.advanced || property.revert.is_some()
    }

    /// The settings of the chosen category, or those a search finds.
    fn shown(&self, search: &str) -> Vec<&NodeProperty> {
        let words: Vec<String> = plain(search).split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            let category = self.categories.iter().find(|category| category.name == self.category);
            return category.into_iter().flat_map(|category| &category.properties).filter(|property| self.visible(property)).collect();
        }
        let found = self.categories.iter().flat_map(|category| &category.properties);
        // A search looks at every setting, the advanced ones too.
        found
            .filter(|property| {
                let name = plain(property.name.trim_start_matches(PREFIX));
                words.iter().all(|word| name.contains(word.as_str()))
            })
            .take(FOUND)
            .collect()
    }

    pub(crate) fn properties(&self) -> impl Iterator<Item = &NodeProperty> {
        self.categories.iter().flat_map(|category| &category.properties)
    }

    /// Whether Godot has yet to list the settings again.
    pub(crate) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// Godot stopped before it answered.
    pub(crate) fn ask_again(&mut self) {
        self.pending = None;
        self.listed = false;
    }

    /// The file changed outside the panel: it is listed again, and undo starts over.
    pub(crate) fn forget(&mut self) {
        self.listed = false;
        self.past.clear();
        self.future.clear();
    }

    /// The edits of the file from the first one, undone ones included, and how many are done.
    pub(crate) fn steps(&self) -> (Vec<String>, usize) {
        let label = |(before, after): &(String, String)| text::changed_key(before, after).unwrap_or_else(|| "Réglage".into());
        (self.past.iter().chain(self.future.iter().rev()).map(label).collect(), self.past.len())
    }

    /// Whether a key goes to an action of the game.
    pub(crate) fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// A click anywhere: undo is the panel's again only if the click is in it.
    pub(crate) fn leave(&mut self) {
        self.active = false;
    }
}

impl Workbench {
    fn project_file(&self) -> PathBuf {
        self.files.root().join("project.godot")
    }

    /// Update the startup selectors in the prepared copy, which keeps its
    /// disabled autoloads, editor plugins and private window settings.
    pub(crate) fn sync_preview_renderer(&self) -> Result<bool, String> {
        let copy = self.preview.join("project.godot");
        let project = std::fs::read_to_string(self.project_file()).map_err(|error| error.to_string())?;
        let prepared = std::fs::read_to_string(&copy).map_err(|error| error.to_string())?;
        let wanted = text::renderer_entries(&project);
        let current = text::renderer_entries(&prepared);
        if current == wanted {
            return Ok(false);
        }
        let changes: Vec<_> = current.into_iter().map(|(name, _)| text::Change { name, ..Default::default() })
            .chain(wanted.into_iter().map(|(name, entry)| text::Change { name, after: Some(entry.into()), ..Default::default() }))
            .collect();
        let updated = text::apply(&prepared, &changes, &[])?;
        let mut staged = tempfile::NamedTempFile::new_in(&self.preview).map_err(|error| error.to_string())?;
        std::io::Write::write_all(&mut staged, updated.as_bytes()).map_err(|error| error.to_string())?;
        staged.persist(copy).map_err(|error| error.to_string())?;
        Ok(true)
    }

    /// Lists the settings when the panel shows, and forgets them when it goes:
    /// another program may change the file meanwhile.
    pub(crate) fn follow_project(&mut self) {
        if !self.panel_shown(Panel::Project) {
            self.project.listed = false;
            self.project.capture = None;
        } else if !self.project.listed && self.project.pending.is_none() {
            self.list_project();
        }
    }

    pub(crate) fn list_project(&mut self) {
        let text = match std::fs::read_to_string(self.project_file()) {
            Ok(text) => text,
            Err(error) => {
                self.project.listed = true;
                self.project.error = Some(format!("Impossible de lire project.godot. {error}"));
                return;
            }
        };
        let open: Vec<&String> = self.properties.expanded.iter().filter(|name| name.starts_with(PREFIX)).collect();
        let request = json!({ "open": open, "text": text });
        self.project.listed = true;
        self.project.pending = self.ask_project("project_list", request);
    }

    pub(crate) fn ask_project(&mut self, command: &str, mut payload: Value) -> Option<u64> {
        let request = self.properties.next_request();
        payload["request"] = json!(request);
        match self.send_command(&format!("{command} {payload}")) {
            Ok(()) => Some(request),
            Err(error) => {
                self.status = format!("Le viewport Godot est indisponible. {error}");
                None
            }
        }
    }

    pub(crate) fn on_project_list(&mut self, message: ProjectList) {
        if self.project.pending != Some(message.request) {
            return;
        }
        self.project.pending = None;
        self.values.settle();
        self.project.error = message.error;
        if self.project.error.is_some() {
            return;
        }
        let project = &mut self.project;
        project.categories = message.categories;
        project.actions = message.actions;
        project.autoloads = message.autoloads;
        project.inputs = message.inputs;
        if let Some(name) = project.reveal.take() {
            project.reveal_action(&name);
        }
        if !project.categories.iter().any(|category| category.name == project.category) {
            project.category = project.categories.first().map(|category| category.name.clone()).unwrap_or_default();
        }
    }

    /// Starts an edit from the file as it is now. One at a time, and never on a list that is out of date.
    fn edit_project(&mut self, command: &str, payload: Value) -> Result<(), String> {
        if self.properties.pending_edit.is_some() || self.project.pending.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let text = std::fs::read_to_string(self.project_file()).map_err(|error| format!("Impossible de lire project.godot. {error}"))?;
        let mut payload = payload;
        payload["text"] = json!(text);
        self.project.editing = text;
        self.properties.pending_edit = self.ask_project(command, payload);
        Ok(())
    }

    pub(crate) fn edit_setting(&mut self, name: &str, value: Value) -> Result<(), String> {
        self.edit_project("project_edit", json!({ "property": name, "value": value }))
    }

    fn edit_action(&mut self, op: &str, name: &str, more: Value) -> Result<(), String> {
        let mut payload = json!({ "op": op, "name": name });
        if let (Value::Object(payload), Value::Object(more)) = (&mut payload, more) {
            payload.extend(more);
        }
        self.edit_project("project_action", payload)
    }

    fn edit_autoload(&mut self, op: &str, name: &str, path: &str) -> Result<(), String> {
        self.edit_project("project_autoload", json!({ "op": op, "name": name, "path": path }))
    }

    fn add_autoload(&mut self, name: &str, path: &str) -> Result<(), String> {
        let path = path.trim();
        let relative = path.strip_prefix("res://").unwrap_or(path);
        if !matches!(Path::new(relative).extension().and_then(|extension| extension.to_str()), Some("gd" | "cs" | "tscn" | "scn")) {
            return Err("Un autoload est un script ou une scène du projet.".into());
        }
        self.files.absolute(Path::new(relative)).map_err(|_| format!("Le fichier res://{relative} n’existe pas."))?;
        let name = if name.trim().is_empty() { autoload_name(relative) } else { name.trim().to_owned() };
        self.edit_autoload("add", &name, &format!("res://{relative}"))
    }

    pub(crate) fn on_project_edit(&mut self, message: ProjectEdit) {
        if self.properties.pending_edit != Some(message.request) {
            return;
        }
        self.properties.pending_edit = None;
        let result = match message.error {
            Some(error) => Err(error),
            None => text::apply(&self.project.editing, &message.changes, &message.order),
        };
        let before = std::mem::take(&mut self.project.editing);
        match result.and_then(|after| self.write_project(&before, &after).map(|()| after)) {
            Ok(after) => {
                if after != before {
                    self.project.past.push((before, after));
                    self.project.future.clear();
                }
                self.project.autoload = Default::default();
                self.status = "project.godot enregistré.".into();
            }
            Err(error) => {
                self.values.settle();
                self.status = error;
            }
        }
        self.list_project();
    }

    /// Changes lines of the file that need no answer from Godot. The panel can undo it.
    pub(crate) fn change_project_text(&mut self, changes: &[Change]) -> Result<(), String> {
        // A list on its way is no edit: the one asked for here replaces it.
        if self.properties.pending_edit.is_some() {
            return Err("Une modification du projet est déjà en cours.".into());
        }
        let before = std::fs::read_to_string(self.project_file()).map_err(|error| format!("Impossible de lire project.godot. {error}"))?;
        let after = text::apply(&before, changes, &[])?;
        if after != before {
            self.write_project(&before, &after)?;
            self.project.past.push((before, after));
            self.project.future.clear();
            self.list_project();
        }
        Ok(())
    }

    /// Writes the file, unless another program changed it since `before`.
    fn write_project(&mut self, before: &str, after: &str) -> Result<(), String> {
        let path = self.project_file();
        if std::fs::read_to_string(&path).ok().as_deref() != Some(before) {
            return Err("project.godot a changé entre-temps. Rien n’a été écrit.".into());
        }
        if before != after {
            std::fs::write(&path, after).map_err(|error| format!("Impossible d’écrire project.godot. {error}"))?;
            self.read_layer_names();
            // Scripts may use an autoload that came or went.
            self.reopen_script_project();
        }
        Ok(())
    }

    pub(crate) fn project_active(&self) -> bool {
        self.project.active && self.panel_shown(Panel::Project)
    }

    pub(crate) fn project_history(&mut self, redo: bool) {
        if self.properties.pending_edit.is_some() || self.project.pending.is_some() {
            return;
        }
        let steps = if redo { &mut self.project.future } else { &mut self.project.past };
        let Some((before, after)) = steps.pop() else {
            self.status = "Rien à annuler dans les réglages du projet.".into();
            if redo {
                self.status = "Rien à rétablir dans les réglages du projet.".into();
            }
            return;
        };
        let (from, to) = if redo { (&before, &after) } else { (&after, &before) };
        match self.write_project(from, to) {
            Ok(()) => {
                self.status = if redo { "Réglage rétabli." } else { "Réglage annulé." }.into();
                let other = if redo { &mut self.project.past } else { &mut self.project.future };
                other.push((before, after));
            }
            Err(error) => {
                // The file is another one now: its earlier steps no longer fit.
                self.project.past.clear();
                self.project.future.clear();
                self.status = error;
            }
        }
        self.list_project();
    }

    pub(crate) fn finish_project_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        let action = |this: &Self, index: usize| this.project.actions.get(index).cloned().ok_or("Cette action n’existe plus.");
        match field {
            Field::Search => {
                self.project.search = text.trim().to_owned();
                Ok(())
            }
            Field::NewAction if text.trim().is_empty() => Ok(()),
            Field::NewAction => {
                if self.project.actions.iter().any(|action| action.name == text.trim()) {
                    return Err(format!("L’action {} existe déjà.", text.trim()));
                }
                self.edit_action("add", text.trim(), json!({}))?;
                self.project.reveal = Some(text.trim().to_owned());
                Ok(())
            }
            Field::ActionName(index) => {
                let name = action(self, index)?.name;
                if name == text.trim() { Ok(()) } else { self.edit_action("rename", &name, json!({ "to": text.trim() })) }
            }
            Field::Deadzone(index) => {
                let action = action(self, index)?;
                let value = crate::numbers::evaluate(text).filter(|value| (0. ..=1.).contains(value));
                let value = value.ok_or("La zone morte va de 0 à 1.")?;
                if value == action.deadzone { Ok(()) } else { self.edit_action("deadzone", &action.name, json!({ "value": value })) }
            }
            Field::AutoloadName => {
                self.project.autoload.0 = text.trim().to_owned();
                Ok(())
            }
            Field::AutoloadPath => {
                self.project.autoload.1 = text.trim().to_owned();
                let (name, path) = self.project.autoload.clone();
                if path.is_empty() { Ok(()) } else { self.add_autoload(&name, &path) }
            }
        }
    }

    /// The next key goes to the action, whatever the editor does with it otherwise.
    pub(crate) fn capture_key(&mut self, key: &gpui::Keystroke) -> bool {
        if self.project.capture.is_none() {
            return false;
        }
        let modifiers = key.modifiers;
        self.capture_event(json!({
            "key": key.key, "code": key_code().map_or(-1, i32::from), "alt": modifiers.alt, "shift": modifiers.shift, "ctrl": modifiers.control, "meta": modifiers.platform,
        }));
        true
    }

    /// Shift, Control, Option or Command alone, once it goes up.
    pub(crate) fn capture_modifiers(&mut self, modifiers: gpui::Modifiers) -> bool {
        let Some(capture) = &mut self.project.capture else { return false };
        if modifiers.modified() {
            capture.modifier = key_code();
            return true;
        }
        let Some(code) = capture.modifier.take() else { return false };
        self.capture_event(json!({ "code": code }));
        true
    }

    fn capture_event(&mut self, event: Value) {
        let Some(capture) = self.project.capture.take() else { return };
        if let Err(error) = self.edit_action("event", &capture.action, json!({ "event": event })) {
            self.status = error;
        }
    }

    // The panel.

    pub(crate) fn setting_rows(&self) -> Vec<(usize, &NodeProperty)> {
        let mut rows = Vec::new();
        for property in self.project.shown(&self.project.search(self.number_input.as_ref())) {
            flatten(std::slice::from_ref(property), 0, &self.properties.expanded, &self.ramps, &mut rows);
        }
        rows
    }

    pub(crate) fn project_panel(&self, cx: &mut Context<Self>) -> Div {
        let project = &self.project;
        let tabs = theme::tool_group().children(Tab::ALL.map(|(tab, label, id)| {
            theme::control(label, project.tab == tab)
                .relative()
                .h(theme::tall(22.))
                .text_size(theme::text(11.))
                .children(self.property_point(format!("project:{id}"), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.project.tab = tab;
                        this.project.capture = None;
                        this.number_input = None;
                        cx.notify();
                    }),
                )
        }));
        let step = |redo: bool, enabled: bool, cx: &mut Context<Self>| {
            let icon = if redo { format!("{}.mirrored", icons::UNDO) } else { icons::UNDO.to_owned() };
            theme::icon_action(&icon, enabled)
                .id(if redo { "project-redo" } else { "project-undo" })
                .size(theme::tall(24.))
                .relative()
                .tooltip(theme::hint(if redo { "Rétablir un réglage du projet" } else { "Annuler un réglage du projet" }))
                .children(self.property_point(if redo { "project:redo" } else { "project:undo" }.into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.project_history(redo);
                        cx.notify();
                    }),
                )
        };
        let history = theme::tool_group().child(step(false, !project.past.is_empty(), cx)).child(step(true, !project.future.is_empty(), cx)).child(
            theme::icon_quiet(icons::RELOAD).id("project-reload").size(theme::tall(24.)).tooltip(theme::hint("Relire project.godot")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.project.pending.is_none() {
                        this.list_project();
                    }
                    cx.notify();
                }),
            ),
        );
        let body = match (&project.error, project.tab) {
            (Some(error), _) => div().p_3().text_size(theme::text(12.)).text_color(rgb(theme::get().warning)).child(error.clone()).into_any_element(),
            (None, Tab::Settings) => self.settings_tab(cx).into_any_element(),
            (None, Tab::Actions) => self.actions_tab(cx).into_any_element(),
            (None, Tab::Autoloads) => self.autoloads_tab(cx).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::get().panel))
            // Before the controls inside: they may open a field or start an edit.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.project.active = true))
            .child(self.pane_header(Panel::Project, "", Some([tabs, history]), cx))
            .child(div().flex_1().min_h_0().child(body))
            .child(self.value_mouse(cx))
    }

    fn project_input(&self, field: Field, label: &'static str, value: String, point: &str, cx: &mut Context<Self>) -> Div {
        let editable = self.properties.pending_edit.is_none();
        self.property_field(InputTarget::Project(field), label, value, editable, format!("project:{point}"), cx)
    }

    fn settings_tab(&self, cx: &mut Context<Self>) -> Div {
        let project = &self.project;
        let search = project.search(self.number_input.as_ref());
        let toggle = theme::control("Avancés", project.advanced)
            .id("project-advanced")
            .h(theme::tall(20.))
            .px_1()
            .relative()
            .text_size(theme::text(11.))
            .tooltip(theme::hint("Montrer aussi les réglages avancés"))
            .children(self.property_point("project:advanced".into(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.project.advanced = !this.project.advanced;
                    cx.notify();
                }),
            );
        let clear = (!project.search.is_empty()).then(|| {
            theme::icon_quiet(icons::CLOSE).id("project-search-clear").size(theme::tall(20.)).tooltip(theme::hint("Vider la recherche")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.project.search.clear();
                    this.number_input = None;
                    cx.notify();
                }),
            )
        });
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .p_1()
            .child(self.project_input(Field::Search, "Rechercher", project.search.clone(), "search", cx))
            .children(clear)
            .child(toggle);
        let mut section = "";
        let mut categories = div().id("project-categories").w(px(150.)).max_w(gpui::relative(0.4)).h_full().flex_none().overflow_y_scroll().track_scroll(&project.lists).p_1().flex().flex_col();
        for category in &project.categories {
            if !category.properties.iter().any(|property| project.visible(property)) {
                continue;
            }
            if section != category.section {
                section = &category.section;
                categories = categories
                    .child(div().flex_none().pt_1().px_1().text_size(theme::text(11.)).font_weight(gpui::FontWeight::SEMIBOLD).child(section.to_owned()));
            }
            let (name, active) = (category.name.clone(), search.is_empty() && category.name == project.category);
            categories = categories.child(
                div()
                    .relative()
                    .flex_none()
                    .px_2()
                    .py(px(2.))
                    .rounded(crate::theme::small())
                    .cursor_pointer()
                    .truncate()
                    .text_size(theme::text(11.))
                    .text_color(rgb(if active { theme::get().accent_text } else { theme::get().muted }))
                    .when(active, |row| row.bg(rgb(theme::get().selected)))
                    .hover(|style| style.bg(rgb(theme::get().hover)))
                    .children(self.property_point(format!("project:category:{name}"), cx))
                    .child(category.title.clone())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.project.category = name.clone();
                            this.project.search.clear();
                            this.number_input = None;
                            this.project.rows.set_offset(gpui::Point::default());
                            cx.notify();
                        }),
                    ),
            );
        }
        let mut rows = div().id("project-settings").flex_1().min_w_0().h_full().overflow_y_scroll().track_scroll(&project.rows).p_1().flex().flex_col().gap_1();
        let shown = self.setting_rows();
        let mut heading = String::new();
        if shown.is_empty() && !project.categories.is_empty() {
            rows = rows.child(div().p_2().text_size(theme::text(12.)).text_color(rgb(theme::get().muted)).child("Aucun réglage trouvé."));
        }
        for (index, (depth, property)) in shown.into_iter().enumerate() {
            if depth == 0 {
                // A search mixes categories: the path of each setting tells them apart.
                let path = property.name.trim_start_matches(PREFIX);
                let group = if search.is_empty() { property.group.clone() } else { path.rsplit_once('/').map(|(path, _)| path.replace('/', " › ")).unwrap_or_default() };
                if group != heading {
                    heading = group;
                    rows = rows.children((!heading.is_empty()).then(|| {
                        div().flex_none().px_1().pt_1().text_size(theme::text(10.)).text_color(rgb(theme::get().disabled)).child(heading.clone())
                    }));
                }
            }
            rows = rows.child(self.property_row(SETTINGS, index, depth, property, cx).flex_none());
        }
        div().size_full().flex().flex_col().child(bar).child(div().flex_1().min_h_0().flex().child(categories).child(rows))
    }

    /// A small button of a row.
    pub(crate) fn project_button(
        &self,
        icon: &'static str,
        id: String,
        hint: &'static str,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self) -> Result<(), String> + 'static,
    ) -> Stateful<Div> {
        theme::icon_action(icon, self.properties.pending_edit.is_none())
            .id(id.clone())
            .relative()
            .flex_none()
            .size(theme::tall(20.))
            .tooltip(theme::hint(hint))
            .children(self.property_point(id, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    this.number_input = None;
                    if let Err(error) = act(this) {
                        this.status = error;
                    }
                    cx.notify();
                }),
            )
    }

    fn actions_tab(&self, cx: &mut Context<Self>) -> Div {
        let project = &self.project;
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .p_1()
            .child(self.project_input(Field::NewAction, "Nouvelle action", String::new(), "new-action", cx))
            .child(
                theme::control("Actions de Godot", project.builtin)
                    .id("project-builtin")
                    .h(theme::tall(20.))
                    .px_1()
                    .relative()
                    .text_size(theme::text(11.))
                    .tooltip(theme::hint("Montrer les actions ui_… des menus et des champs"))
                    .children(self.property_point("project:builtin".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.project.builtin = !this.project.builtin;
                            cx.notify();
                        }),
                    ),
            );
        let mut list = div().id("project-actions").flex_1().min_h_0().overflow_y_scroll().track_scroll(&project.rows).p_1().flex().flex_col().gap_1();
        let mut shown = 0;
        for (index, action) in project.actions.iter().enumerate() {
            if !project.shows(action) {
                continue;
            }
            shown += 1;
            list = list.child(self.action_row(index, action, cx));
        }
        if shown == 0 {
            list = list.child(div().p_2().text_size(theme::text(12.)).text_color(rgb(theme::get().muted)).child("Aucune action. Tapez un nom, par exemple saut."));
        }
        div().size_full().flex().flex_col().child(bar).child(list)
    }

    fn action_row(&self, index: usize, action: &Action, cx: &mut Context<Self>) -> Div {
        let name = action.name.clone();
        let title = if action.builtin {
            div().flex_1().min_w_0().px_1().truncate().text_size(theme::text(11.)).child(name.clone())
        } else {
            self.project_input(Field::ActionName(index), "", name.clone(), &format!("action:{name}"), cx)
        };
        let deadzone = self
            .project_input(Field::Deadzone(index), "Zone morte", crate::properties::short(action.deadzone), &format!("deadzone:{name}"), cx)
            .flex_none()
            .w(px(112.));
        let (added, removed) = (name.clone(), name.clone());
        let capture = self.project.capture.as_ref().filter(|capture| capture.action == name);
        let add = self.project_button(icons::ADD, format!("project:add:{name}"), "Ajouter une touche ou un bouton", cx, move |this| {
            this.project.capture = Some(Capture { action: added.clone(), modifier: None, listed: false });
            this.project.reveal_action(&added);
            this.status = "Appuyez sur la touche à ajouter.".into();
            Ok(())
        });
        let remove = (!action.builtin || action.changed).then(|| {
            let (icon, hint) = if action.builtin { (icons::REVERT, "Remettre les touches de Godot") } else { (icons::REMOVE, "Supprimer l’action") };
            self.project_button(icon, format!("project:remove:{name}"), hint, cx, move |this| this.edit_action("remove", &removed, json!({})))
        });
        let events = action.events.iter().enumerate().map(|(event, label)| {
            let name = name.clone();
            div()
                .flex()
                .items_center()
                .gap_1()
                .pl_2()
                .rounded(crate::theme::small())
                .bg(rgb(theme::get().control))
                .text_size(theme::text(11.))
                .child(label.clone())
                .child(self.project_button(icons::CLOSE, format!("project:event:{name}:{event}"), "Retirer", cx, move |this| {
                    this.edit_action("unevent", &name, json!({ "index": event }))
                }))
        });
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded(crate::theme::medium())
            .bg(rgb(theme::get().chrome))
            .child(div().flex().items_center().gap_1().child(title).child(deadzone).child(add).children(remove))
            .children((!action.events.is_empty()).then(|| div().flex().flex_wrap().gap_1().children(events)))
            .children(capture.map(|capture| self.capture_box(capture, cx)))
    }

    /// Where an action takes its next key, or a button of the mouse.
    fn capture_box(&self, capture: &Capture, cx: &mut Context<Self>) -> Div {
        const BUTTONS: [(MouseButton, u8); 5] = [
            (MouseButton::Left, 1),
            (MouseButton::Right, 2),
            (MouseButton::Middle, 3),
            (MouseButton::Navigate(NavigationDirection::Back), 8),
            (MouseButton::Navigate(NavigationDirection::Forward), 9),
        ];
        let mut target = div()
            .relative()
            .flex_1()
            .min_w_0()
            .px_2()
            .py_1()
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(theme::get().accent))
            .bg(rgb(theme::get().field))
            .text_size(theme::text(11.))
            .children(self.property_point("project:capture".into(), cx))
            .child("Appuyez sur une touche, ou cliquez ici avec un bouton de la souris.");
        for (button, index) in BUTTONS {
            target = target.on_mouse_down(
                button,
                cx.listener(move |this, _, _, cx| {
                    this.capture_event(json!({ "mouse": index }));
                    cx.notify();
                }),
            );
        }
        let listed = capture.listed;
        let list = theme::control("Manette, souris", listed).gap_1().child(theme::menu_arrow()).relative().flex_none().h(theme::tall(22.)).px_1().text_size(theme::text(11.)).children(self.property_point("project:inputs".into(), cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                if let Some(capture) = &mut this.project.capture {
                    capture.listed = !listed;
                    let action = capture.action.clone();
                    this.project.reveal_action(&action);
                }
                cx.notify();
            }),
        );
        let cancel = self.project_button(icons::CLOSE, "project:cancel".into(), "Annuler", cx, |this| {
            this.project.capture = None;
            this.status.clear();
            Ok(())
        });
        let inputs = self.project.inputs.iter().filter(|_| listed).map(|input| {
            let event = input.event.clone();
            theme::control(input.label.clone(), false).relative().h(theme::tall(20.)).px_1().text_size(theme::text(11.)).children(self.property_point(format!("project:input:{}", input.label), cx)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.capture_event(event.clone());
                    cx.notify();
                }),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().flex().items_center().gap_1().child(target).child(list).child(cancel))
            .children(listed.then(|| div().flex().flex_wrap().gap_1().children(inputs)))
    }

    fn autoloads_tab(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (name, path) = self.project.autoload.clone();
        let (new_name, new_path) = (name.clone(), path.clone());
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .p_1()
            .child(self.project_input(Field::AutoloadName, "Nom", name, "autoload-name", cx))
            .child(self.project_input(Field::AutoloadPath, "Fichier", path, "autoload-path", cx).flex_grow(2.))
            .child(self.project_button(icons::ADD, "project:autoload-add".into(), "Ajouter l’autoload", cx, move |this| this.add_autoload(&new_name, &new_path)));
        let mut list = div().id("project-autoloads").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.project.rows).p_1().flex().flex_col().gap_1();
        for (index, autoload) in self.project.autoloads.iter().enumerate() {
            let names = [(); 3].map(|()| autoload.name.clone());
            let [up, removed, global] = names;
            list = list.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_1()
                    .rounded(crate::theme::medium())
                    .bg(rgb(theme::get().chrome))
                    .text_size(theme::text(11.))
                    .child(div().w(px(130.)).flex_none().truncate().child(autoload.name.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_color(rgb(theme::get().muted)).child(autoload.path.clone()))
                    .child(
                        theme::control("Global", autoload.global)
                            .id(format!("autoload-global-{index}"))
                            .relative()
                            .h(theme::tall(20.))
                            .px_1()
                            .text_size(theme::text(11.))
                            .tooltip(theme::hint("Les scripts l’appellent par son nom"))
                            .children(self.property_point(format!("project:global:{}", autoload.name), cx))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(error) = this.edit_autoload("global", &global, "") {
                                        this.status = error;
                                    }
                                    cx.notify();
                                }),
                            ),
                    )
                    .children((index > 0).then(|| {
                        self.project_button(icons::PREVIOUS, format!("project:up:{up}"), "Charger plus tôt", cx, move |this| this.edit_autoload("up", &up, ""))
                    }))
                    .child(self.project_button(icons::REMOVE, format!("project:unload:{removed}"), "Retirer", cx, move |this| this.edit_autoload("remove", &removed, ""))),
            );
        }
        if self.project.autoloads.is_empty() {
            list = list.child(
                div().p_2().text_size(theme::text(12.)).text_color(rgb(theme::get().muted)).child("Aucun autoload. Glissez ici un script ou une scène depuis Fichiers."),
            );
        }
        let highlight = |style: gpui::StyleRefinement| style.bg(rgb(theme::get().selected));
        div()
            .id("project-autoload-drop")
            .size_full()
            .flex()
            .flex_col()
            .drag_over::<ProjectFileDrag>(move |style, _, _, _| highlight(style))
            .drag_over::<SceneFileDrag>(move |style, _, _, _| highlight(style))
            .on_drop(cx.listener(|this, drag: &ProjectFileDrag, _, cx| this.drop_autoload(&drag.0, cx)))
            .on_drop(cx.listener(|this, drag: &SceneFileDrag, _, cx| this.drop_autoload(&drag.0, cx)))
            .child(bar)
            .child(list)
    }

    fn drop_autoload(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Err(error) = self.add_autoload("", &path.to_string_lossy()) {
            self.status = error;
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_an_autoload_after_its_file() {
        assert_eq!(autoload_name("res://game/player_state.gd"), "PlayerState");
        assert_eq!(autoload_name("Main.tscn"), "Main");
    }

    #[test]
    fn a_search_finds_words_in_any_order() {
        let property = |name: &str, advanced: bool| -> NodeProperty {
            serde_json::from_value(json!({ "name": format!("{PREFIX}{name}"), "label": "", "kind": "int", "advanced": advanced })).unwrap()
        };
        let category = |name: &str, properties| Category { name: name.into(), section: String::new(), title: String::new(), properties };
        let project = Project {
            categories: vec![
                category("display/window", vec![property("display/window/size/viewport_width", false), property("display/window/size/mode", true)]),
                category("physics/3d", vec![property("physics/3d/default_gravity", false)]),
            ],
            category: "display/window".into(),
            ..Default::default()
        };
        let names = |search: &str| project.shown(search).iter().map(|property| property.name.rsplit('/').next().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(names(""), ["viewport_width"], "advanced settings wait for their button");
        assert_eq!(names("mode window"), ["mode"]);
        assert_eq!(names("Gravity 3d"), ["default_gravity"]);
    }
}
