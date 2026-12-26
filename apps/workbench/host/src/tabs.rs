//! Several scenes in one window. The active scene lives in the workbench
//! fields; each other tab keeps its document, history, selection and panels
//! here. Switching swaps them and loads the other scene's text, unsaved
//! edits included, in the same Godot preview, which keeps each scene's camera.
//!
//! The open tabs of each project are kept between launches, like in Godot's
//! editor: the other scenes come back as tabs, loaded when they are shown.
//!
//! A resource file (`.tres`) is shared: the preview shows the one version
//! with edits, whichever tab made them. Only that tab changes the file until
//! it saves it, or closes without saving, which brings the saved version back.

use crate::{Document, FileText, Pose, ReloadAction, SceneNode, Workbench, animation, properties, theme};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The open scenes of one project, relative to it, and the one shown.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Session {
    pub tabs: Vec<String>,
    pub active: String,
    /// The open scripts, and the one shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
}

/// The sessions of every project, by project folder.
#[derive(Default, Deserialize, Serialize)]
struct Sessions {
    projects: BTreeMap<String, Session>,
    /// When each project was last opened, in seconds since 1970.
    #[serde(default)]
    opened: BTreeMap<String, u64>,
    /// The breakpoints of each project, by script.
    #[serde(default)]
    breakpoints: BTreeMap<String, crate::debugger::Lines>,
}

/// Where the sessions are kept. Tests keep none, unless they name a file.
pub fn session_path(verify: bool) -> Option<PathBuf> {
    std::env::var_os("WORKBENCH_SESSION").map(PathBuf::from).or_else(|| {
        (!verify).then(crate::projects::support).flatten().map(|folder| folder.join("sessions.json"))
    })
}

fn read_sessions(path: &Path) -> Sessions {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// When each known project was last opened, or 0 when that was not kept.
pub fn opened_projects(path: Option<&Path>) -> BTreeMap<String, u64> {
    let sessions = path.map(read_sessions).unwrap_or_default();
    let opened = |project: &str| sessions.opened.get(project).copied().unwrap_or_default();
    sessions.projects.keys().map(|project| (project.clone(), opened(project))).collect()
}

/// The scene shown last in a project.
pub fn last_scene(path: Option<&Path>, project: &Path) -> Option<String> {
    let session = read_sessions(path?).projects.remove(&*project.to_string_lossy())?;
    Some(session.active)
}

/// The breakpoints of a project, in the scripts it still has.
pub fn breakpoints(path: Option<&Path>, files: &crate::files::Files) -> crate::debugger::Lines {
    let mut lines = path.and_then(|path| read_sessions(path).breakpoints.remove(&*files.root().to_string_lossy())).unwrap_or_default();
    lines.retain(|script, _| script.strip_prefix("res://").is_some_and(|file| files.root().join(file).is_file()));
    lines
}

pub fn write_breakpoints(path: &Path, project: &str, lines: &crate::debugger::Lines) -> std::io::Result<()> {
    let mut sessions = read_sessions(path);
    if lines.is_empty() {
        sessions.breakpoints.remove(project);
    } else {
        sessions.breakpoints.insert(project.to_owned(), lines.clone());
    }
    save_sessions(path, &sessions)
}

/// Writes the session of one project, keeping the others. It is in use now.
fn write_session(path: &Path, project: &str, session: &Session) -> std::io::Result<()> {
    let mut sessions = read_sessions(path);
    sessions.projects.insert(project.to_owned(), session.clone());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    sessions.opened.insert(project.to_owned(), now.unwrap_or_default().as_secs());
    save_sessions(path, &sessions)
}

fn save_sessions(path: &Path, sessions: &Sessions) -> std::io::Result<()> {
    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut staged, sessions)?;
    writeln!(staged)?;
    staged.persist(path)?;
    Ok(())
}

/// The tabs of the last session around the scene being opened: the other
/// scenes that still exist come back in their order, not loaded yet. A
/// scene the last session did not have goes last.
fn restored_tabs(session: &Session, scene: &str, files: &crate::files::Files) -> (Vec<Option<SceneTab>>, usize) {
    let mut entries = Vec::new();
    let mut active = None;
    for tab in &session.tabs {
        if tab == scene {
            if active.is_none() {
                active = Some(entries.len());
                entries.push(None);
            }
            continue;
        }
        let document = Path::new(tab)
            .extension()
            .is_some_and(|extension| extension == "tscn")
            .then(|| files.absolute(Path::new(tab)).ok())
            .flatten()
            .and_then(|path| Document::open(path).ok());
        if let Some(document) = document
            && !entries.iter().flatten().any(|known: &SceneTab| known.scene == *tab)
        {
            entries.push(Some(SceneTab::new(tab.clone(), document)));
        }
    }
    let active = active.unwrap_or_else(|| {
        entries.push(None);
        entries.len() - 1
    });
    (entries, active)
}

pub struct SceneTab {
    pub scene: String,
    pub document: Document,
    nodes: Arc<Vec<SceneNode>>,
    pub(crate) selection: String,
    pub(crate) selected_paths: Arc<Vec<String>>,
    pose: Option<Pose>,
    animation: animation::Animation,
    properties: properties::Properties,
}

impl SceneTab {
    pub(crate) fn new(scene: String, document: Document) -> Self {
        Self {
            scene,
            document,
            nodes: Arc::default(),
            selection: String::new(),
            selected_paths: Arc::default(),
            pose: None,
            animation: animation::Animation::default(),
            properties: properties::Properties::default(),
        }
    }
}

/// The names of new scenes, before their number.
const NEW_SCENE: &str = "[nouvelle] ";

/// Whether this is a new scene without a file, by its name.
pub(crate) fn is_new_scene(scene: &str) -> bool {
    scene.starts_with(NEW_SCENE)
}

#[derive(Default)]
pub struct Tabs {
    /// One entry per tab, in order. The active tab's entry is empty: its state is the workbench's.
    pub entries: Vec<Option<SceneTab>>,
    pub active: usize,
    /// A modified tab whose × was clicked once: the next click closes it without saving.
    armed: Option<usize>,
    /// The tab to drop once the switch away from it is done.
    pub closing: Option<String>,
    /// The last scene closed, to open it again.
    pub(crate) closed: Option<String>,
    /// Saved versions of resource files a tab closed without saving had changed,
    /// for the next reload to put back in the preview.
    pub restore: Vec<FileText>,
    /// The sessions file, the project's folder in it, and what it holds now.
    pub(crate) session: Option<(PathBuf, String)>,
    saved: Option<Session>,
    /// Whether this launch wrote when the project was opened.
    dated: bool,
}

impl Tabs {
    /// The tabs of the project's last session, around the scene being opened.
    pub fn open(session: Option<PathBuf>, scene: &str, files: &crate::files::Files) -> Self {
        let project = files.root().to_string_lossy().into_owned();
        let last = session.as_deref().map(read_sessions).and_then(|mut sessions| sessions.projects.remove(&project));
        let (entries, active) = match &last {
            Some(last) => restored_tabs(last, scene, files),
            None => (vec![None], 0),
        };
        Self { entries, active, session: session.map(|path| (path, project)), saved: last, ..Self::default() }
    }
}

impl Tabs {
    /// The scripts of the project's last session, and the one shown.
    pub fn last_scripts(&self) -> (Vec<String>, Option<String>) {
        self.saved.as_ref().map(|last| (last.scripts.clone(), last.script.clone())).unwrap_or_default()
    }
}

impl Workbench {
    pub(super) fn tab_scene(&self, index: usize) -> &str {
        match &self.tabs.entries[index] {
            Some(tab) => &tab.scene,
            None => &self.scene,
        }
    }

    pub(super) fn tab_dirty(&self, index: usize) -> bool {
        match &self.tabs.entries[index] {
            Some(tab) => tab.document.dirty(),
            None => self.document.dirty(),
        }
    }

    /// The other tab with unsaved edits in a resource file, if any: only it changes the file.
    pub(super) fn check_file_free(&self, path: &str) -> Result<(), String> {
        match self.tabs.entries.iter().flatten().find(|tab| tab.document.file_changed(path)) {
            Some(tab) => Err(format!(
                "{} a des modifications non enregistrées dans l’onglet {} : enregistrez-les ou fermez cet onglet d’abord.",
                path.trim_start_matches("res://"),
                tab.scene
            )),
            None => Ok(()),
        }
    }

    /// The resource files a reload writes in the preview: the active scene's,
    /// with the other tabs' unsaved edits over them, and saved versions to put back.
    pub(super) fn shared_files(&self, files: &[FileText]) -> Vec<FileText> {
        let mut shared = files.to_vec();
        let closing = self.tabs.closing.as_deref();
        let others = self.tabs.entries.iter().flatten().filter(|tab| Some(tab.scene.as_str()) != closing);
        for file in others.flat_map(|tab| tab.document.changed_files()) {
            match shared.iter_mut().find(|known| known.path == file.path) {
                Some(known) if !self.document.file_changed(&file.path) => known.text = file.text,
                Some(_) => {}
                None => shared.push(file),
            }
        }
        for file in &self.tabs.restore {
            if !shared.iter().any(|known| known.path == file.path) {
                shared.push(file.clone());
            }
        }
        shared
    }

    /// Resource files the active scene saved: the other tabs follow them.
    pub(super) fn follow_saved_files(&mut self, files: &[FileText]) {
        for tab in self.tabs.entries.iter_mut().flatten() {
            for file in files {
                tab.document.follow_saved_file(&file.path, &file.text);
            }
        }
    }

    /// Refuses to instance a scene another tab has unsaved edits in: the
    /// instance would show the saved file, not what that tab shows.
    pub(super) fn check_scene_saved(&self, relative: &Path) -> Result<(), String> {
        let scene = relative.to_string_lossy();
        match self.tabs.entries.iter().flatten().find(|tab| tab.scene == scene && tab.document.dirty()) {
            Some(tab) => Err(format!("{} a des modifications non enregistrées : enregistrez-la avant de l’instancier.", tab.scene)),
            None => Ok(()),
        }
    }

    /// Whether any open scene has edits not saved yet.
    pub(super) fn any_dirty(&self) -> bool {
        (0..self.tabs.entries.len()).any(|index| self.tab_dirty(index)) || self.script_dirty()
    }

    /// Keeps the open tabs for the next launch, when they changed.
    pub(super) fn remember_tabs(&mut self) {
        let Some((path, project)) = &self.tabs.session else { return };
        let (scripts, script) = self.script_session();
        // A new scene has no file to open again.
        let tabs: Vec<String> = self.documents().filter(|(_, document)| !document.unwritten()).map(|(scene, _)| scene.to_owned()).collect();
        let tabs: Vec<String> = (0..self.tabs.entries.len()).map(|index| self.tab_scene(index).to_owned()).filter(|scene| tabs.contains(scene)).collect();
        let Some(active) = tabs.iter().find(|scene| **scene == self.scene).or(tabs.first()).cloned() else { return };
        let session = Session {
            tabs,
            active,
            scripts,
            script,
        };
        if self.tabs.saved.as_ref() == Some(&session) && self.tabs.dated {
            return;
        }
        match write_session(path, project, &session) {
            Ok(()) => {
                self.tabs.saved = Some(session);
                self.tabs.dated = true;
            }
            Err(error) => self.status = format!("Impossible d’enregistrer les onglets ouverts. {error}"),
        }
    }

    /// Moves the workbench to another tab's state, without asking Godot.
    fn swap_active(&mut self, index: usize) {
        let mut tab = self.tabs.entries[index].take().expect("an inactive tab keeps its state");
        std::mem::swap(&mut self.scene, &mut tab.scene);
        std::mem::swap(&mut self.document, &mut tab.document);
        std::mem::swap(&mut self.nodes, &mut tab.nodes);
        std::mem::swap(&mut self.selection, &mut tab.selection);
        std::mem::swap(&mut self.selected_paths, &mut tab.selected_paths);
        std::mem::swap(&mut self.pose, &mut tab.pose);
        std::mem::swap(&mut self.animation, &mut tab.animation);
        std::mem::swap(&mut self.properties, &mut tab.properties);
        self.tabs.entries[self.tabs.active] = Some(tab);
        self.tabs.active = index;
        self.tabs.armed = None;
    }

    /// Shows another open scene. Godot loads its text, and the selection comes back.
    pub(super) fn switch_tab(&mut self, index: usize) -> Result<(), String> {
        if index == self.tabs.active || index >= self.tabs.entries.len() {
            return Ok(());
        }
        if self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        let back = self.tabs.active;
        let from = self.scene.clone();
        self.number_input = None;
        self.rename_input = None;
        self.add_palette = false;
        self.canvas_presets = false;
        self.placing = None;
        self.stop_cells();
        self.camera_view = None;
        self.swap_active(index);
        let switch = serde_json::json!({ "from": from, "to": self.scene });
        let paths = self.selected_paths.to_vec();
        let started = self
            .stage_reload_with(self.document.text(), &paths, None, Some(switch), &self.document.files())
            .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Switch { back }));
        if let Err(error) = started {
            self.swap_active(back);
            return Err(error);
        }
        Ok(())
    }

    /// Godot could not show the other scene: the workbench goes back to the previous tab.
    pub(super) fn cancel_switch(&mut self, back: usize) {
        self.swap_active(back);
        self.tabs.closing = None;
    }

    /// A switch is done: drop the tab being closed, if any.
    pub(super) fn finish_switch(&mut self) {
        self.goal = None;
        if let Some(scene) = self.tabs.closing.take()
            && let Some(index) = (0..self.tabs.entries.len()).find(|&index| index != self.tabs.active && self.tab_scene(index) == scene)
        {
            self.tabs.entries.remove(index);
            if index < self.tabs.active {
                self.tabs.active -= 1;
            }
        }
        self.remember_tabs();
    }

    /// Shows a scene in its tab, with one node selected.
    pub(super) fn open_tab_at(&mut self, relative: &Path, node: &str) -> Result<(), String> {
        let scene = relative.to_string_lossy().into_owned();
        if scene == self.scene {
            self.select(node, false);
            return Ok(());
        }
        let known = self.tabs.entries.iter().position(|tab| tab.as_ref().is_some_and(|tab| tab.scene == scene));
        let index = match known {
            Some(index) => index,
            None => {
                let path = self.files.absolute(relative).map_err(|error| format!("Impossible d’ouvrir cette scène. {error}"))?;
                self.tabs.entries.push(Some(SceneTab::new(scene, Document::open(path)?)));
                self.tabs.entries.len() - 1
            }
        };
        if let Some(tab) = &mut self.tabs.entries[index] {
            tab.selection = node.to_owned();
            tab.selected_paths = Arc::new(vec![node.to_owned()]);
            tab.pose = None;
        }
        if let Err(error) = self.switch_tab(index) {
            if known.is_none() {
                self.tabs.entries.pop();
            }
            return Err(error);
        }
        Ok(())
    }

    /// Opens a scene of the project in a tab, or shows its tab if it is open.
    pub(super) fn open_tab(&mut self, relative: &Path) -> Result<(), String> {
        let scene = relative.to_string_lossy().into_owned();
        if let Some(index) = (0..self.tabs.entries.len()).find(|&index| self.tab_scene(index) == scene) {
            return self.switch_tab(index);
        }
        let path = self.files.absolute(relative).map_err(|error| format!("Impossible d’ouvrir cette scène. {error}"))?;
        let document = Document::open(path)?;
        self.tabs.entries.push(Some(SceneTab::new(scene, document)));
        let index = self.tabs.entries.len() - 1;
        if let Err(error) = self.switch_tab(index) {
            self.tabs.entries.pop();
            return Err(error);
        }
        Ok(())
    }

    /// What a tab says in place of the name of a file that is not there yet.
    pub(super) fn new_scene_title(&self, index: usize) -> Option<&'static str> {
        let document = self.tabs.entries.get(index)?.as_ref().map_or(&self.document, |tab| &tab.document);
        document.unwritten().then_some(if document.is_empty() { "[vide]" } else { "[non enregistrée]" })
    }

    /// A tab with an empty scene, as Godot's ⌘N. An empty one that is open already will do.
    pub(super) fn new_scene(&mut self) {
        let empty = (0..self.tabs.entries.len()).find(|&index| self.new_scene_title(index) == Some("[vide]"));
        let index = empty.unwrap_or_else(|| self.push_new_scene());
        if let Err(error) = self.switch_tab(index) {
            if empty.is_none() {
                self.tabs.entries.pop();
            }
            self.status = error;
        }
    }

    fn push_new_scene(&mut self) -> usize {
        // No file of a project has such a name: it only tells the tabs apart.
        let taken = |name: &String| self.documents().any(|(scene, _)| scene == name);
        let scene = (1..).map(|count| format!("{NEW_SCENE}{count}")).find(|name| !taken(name)).expect("a free name");
        let document = Document::blank(self.files.root().join(&scene));
        self.tabs.entries.push(Some(SceneTab::new(scene, document)));
        self.tabs.entries.len() - 1
    }

    pub(super) fn close_scene(&mut self, index: usize) {
        let mut added = false;
        if self.tabs.entries.len() < 2 {
            if self.document.is_empty() {
                return;
            }
            // Godot shows an empty scene once the last one is closed.
            if !self.tab_dirty(0) || self.tabs.armed == Some(0) {
                self.push_new_scene();
                added = true;
            } else {
                self.tabs.armed = Some(0);
                self.status = format!("{} n’est pas enregistrée : cliquez encore sur × pour la fermer sans enregistrer.", self.new_scene_title(0).unwrap_or(&self.scene));
                return;
            }
        }
        if let Err(error) = self.close_tab(index) {
            if added {
                self.tabs.entries.pop();
            }
            self.status = error;
        }
    }

    /// Opens again the last scene closed.
    pub(super) fn reopen_scene(&mut self) {
        match self.tabs.closed.take() {
            Some(scene) => {
                if let Err(error) = self.open_tab(Path::new(&scene)) {
                    self.status = error;
                }
            }
            None => self.status = "Aucune scène n’a été fermée.".into(),
        }
    }

    pub(super) fn step_scene(&mut self, forward: bool) {
        let count = self.tabs.entries.len();
        if count > 1 && let Err(error) = self.switch_tab((self.tabs.active + if forward { 1 } else { count - 1 }) % count) {
            self.status = error;
        }
    }

    /// Asks for a scene of the project with the system's window.
    pub(super) fn ask_for_scene(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Ouvrir".into()) });
        cx.spawn(async move |entity, cx| {
            let Ok(Ok(Some(paths))) = answer.await else { return };
            let _ = entity.update(cx, |this, cx| {
                for path in paths {
                    let result = match path.strip_prefix(this.files.root()) {
                        Ok(relative) if relative.extension().is_some_and(|extension| extension == "tscn") => this.open_tab(relative),
                        Ok(_) => Err("Choisissez une scène .tscn.".into()),
                        Err(_) => Err("Cette scène n’est pas dans le projet ouvert.".into()),
                    };
                    if let Err(error) = result {
                        this.status = error;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Closes a tab. A modified one asks for a second click, and its edits are lost.
    pub(super) fn close_tab(&mut self, index: usize) -> Result<(), String> {
        if self.tabs.entries.len() < 2 || index >= self.tabs.entries.len() {
            return Ok(());
        }
        if self.tab_dirty(index) && self.tabs.armed != Some(index) {
            self.tabs.armed = Some(index);
            return Err(format!("{} n’est pas enregistrée : cliquez encore sur × pour la fermer sans enregistrer.", self.new_scene_title(index).unwrap_or(self.tab_scene(index))));
        }
        if self.new_scene_title(index).is_none() {
            self.tabs.closed = Some(self.tab_scene(index).to_owned());
        }
        if self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        if index != self.tabs.active {
            let discarded = self.tabs.entries[index].as_ref().map(|tab| tab.document.discarded_files()).unwrap_or_default();
            self.tabs.entries.remove(index);
            if index < self.tabs.active {
                self.tabs.active -= 1;
            }
            self.tabs.armed = None;
            self.remember_tabs();
            if discarded.is_empty() {
                return Ok(());
            }
            // The active scene may show the dropped edits: Godot reads the saved files again.
            self.tabs.restore.extend(discarded);
            let paths = self.selected_paths.to_vec();
            return self
                .stage_reload(self.document.text(), &paths, None, &self.document.files())
                .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Refresh));
        }
        let next = if index + 1 < self.tabs.entries.len() { index + 1 } else { index - 1 };
        let discarded = self.document.discarded_files();
        self.tabs.closing = Some(self.scene.clone());
        self.tabs.restore.extend(discarded.iter().cloned());
        self.switch_tab(next).inspect_err(|_| {
            self.tabs.closing = None;
            self.tabs.restore.retain(|file| !discarded.contains(file));
        })
    }

    /// The open scenes, above the scene's folder, when there is more than one.
    pub(super) fn tab_strip(&self, cx: &mut Context<Self>) -> Div {
        let mut strip = div().flex().items_center().gap_1().min_w_0().overflow_hidden();
        for index in 0..self.tabs.entries.len() {
            let scene = self.tab_scene(index);
            let name = self.new_scene_title(index).unwrap_or_else(|| Path::new(scene).file_name().and_then(|name| name.to_str()).unwrap_or(scene)).to_owned();
            let active = index == self.tabs.active;
            let dirty = self.tab_dirty(index);
            strip = strip.child(
                div()
                    .id(("scene-tab", index))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .h(theme::tall(24.))
                    .pl_2()
                    .pr_1()
                    .rounded(crate::theme::medium())
                    .cursor_pointer()
                    .bg(rgb(if active { theme::get().selected } else { theme::get().chrome }))
                    .hover(move |tab| tab.bg(rgb(if active { theme::get().selected } else { theme::get().hover })))
                    .text_size(theme::text(if active { 14. } else { 12. }))
                    .font_weight(if active { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                    .text_color(rgb(if active { theme::get().text } else { theme::get().muted }))
                    .children(self.tab_point(format!("tab:{scene}"), cx))
                    .child(name.clone())
                    .children(dirty.then(|| theme::dot(theme::get().warning)))
                    // A click shows the tab. Another scene's tab can also be dragged into
                    // the 3D view or onto a node of the tree, like a file of Fichiers.
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(error) = this.switch_tab(index) {
                            this.status = error;
                        }
                        cx.notify();
                    }))
                    .when(!active, |tab| {
                        tab.on_drag(crate::files::SceneFileDrag(PathBuf::from(scene)), move |_, _, _, cx| {
                            cx.new(|_| crate::workspaces::DragLabel(name.clone().into()))
                        })
                    })
                    .child(
                        div()
                            .id(("scene-tab-close", index))
                            .relative()
                            .px_1()
                            .rounded(crate::theme::small())
                            .text_size(theme::text(11.))
                            .text_color(rgb(theme::get().disabled))
                            .hover(|close| close.text_color(rgb(theme::get().text)).bg(rgb(theme::get().control)))
                            .children(self.tab_point(format!("close:{scene}"), cx))
                            .child(theme::icon("Close", theme::get().muted).size(px(12.)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Err(error) = this.close_tab(index) {
                                    this.status = error;
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        strip
    }

    fn tab_point(&self, name: String, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        (self.modes.session || self.modes.tabs).then(|| {
            let entity = cx.entity();
            crate::workspaces::hit_box(move |hitbox, cx| {
                entity.update(cx, |this, _| {
                    let point = this.test.mark(name.clone(), hitbox);
                    this.test.points.insert(name.clone(), point);
                });
            })
        })
    }
}

/// The clicks of the tabs test: show the stage again, and close the modified coin.
pub(super) fn verify_step(step: &str, entity: &gpui::WeakEntity<Workbench>, window: &mut gpui::Window, cx: &mut gpui::App) {
    use crate::{TestInput, run_test_input};
    let point = |name: &str, window: &mut gpui::Window, cx: &mut gpui::App| {
        window.draw(cx).clear(cx);
        entity.update(cx, |this, _| *this.test.points.get(name).unwrap_or_else(|| panic!("{name} was not drawn"))).unwrap()
    };
    match step {
        "stage" => {
            run_test_input(TestInput::Click(point("tab:stage/stage.tscn", window, cx)), window, cx);
            entity.update(cx, |this, _| assert!(this.pending_reload.is_some(), "the click did not switch: {}", this.status)).unwrap();
        }
        "drag-coin" => {
            // Drag the coin's tab onto ExtraFloor1 in the tree, with real mouse events.
            let start = point("tab:coin/coin.tscn", window, cx);
            let end = entity.update(cx, |this, _| this.test.scene_row.expect("the ExtraFloor1 row was drawn")).unwrap();
            run_test_input(TestInput::BoxPreview { start, end }, window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Release(end), window, cx);
            entity
                .update(cx, |this, _| {
                    assert_eq!(this.scene, "stage/stage.tscn", "dragging a tab does not show it");
                    assert!(this.pending_tree_instance.is_some(), "the drop placed no instance: {}", this.status);
                })
                .unwrap();
        }
        "close-coin" => {
            // A modified tab asks for a second click.
            run_test_input(TestInput::Click(point("close:coin/coin.tscn", window, cx)), window, cx);
            entity
                .update(cx, |this, _| {
                    assert_eq!(this.tabs.entries.len(), 2, "the first click only warns");
                    assert!(this.status.contains("cliquez encore"), "{}", this.status);
                })
                .unwrap();
            run_test_input(TestInput::Click(point("close:coin/coin.tscn", window, cx)), window, cx);
            entity
                .update(cx, |this, _| {
                    assert_eq!(this.tabs.entries.len(), 1, "the second click closes the coin");
                    assert!(!this.any_dirty(), "the coin edits are dropped, the stage is clean");
                    assert!(this.pending_reload.is_some(), "the dropped file edit reloads the preview: {}", this.status);
                    println!("TABS CLOSE PASS the modified coin closes after a second click");
                })
                .unwrap();
        }
        step => panic!("unknown tabs step {step}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, crate::files::Files) {
        let dir = tempfile::tempdir().unwrap();
        for scene in ["a.tscn", "b.tscn", "c.tscn"] {
            std::fs::write(dir.path().join(scene), "[gd_scene format=3]\n\n[node name=\"Root\" type=\"Node3D\"]\n").unwrap();
        }
        std::fs::write(dir.path().join("project.godot"), "config_version=5\n").unwrap();
        // open.sh gives the real path, without links: /private/var on macOS.
        let root = dir.path().canonicalize().unwrap();
        let files = crate::files::Files::open(&root.join("a.tscn"), Path::new("a.tscn"));
        (dir, files)
    }

    #[test]
    fn reopens_the_tabs_of_the_last_session_around_the_opened_scene() {
        let (_dir, files) = project();
        let last = Session {
            tabs: ["b.tscn", "gone.tscn", "a.tscn", "notes.txt", "../a.tscn", "b.tscn"].map(String::from).to_vec(),
            active: "b.tscn".into(),
            ..Session::default()
        };
        let (entries, active) = restored_tabs(&last, "a.tscn", &files);
        let scenes: Vec<_> = entries.iter().map(|entry| entry.as_ref().map(|tab| tab.scene.as_str())).collect();
        assert_eq!(scenes, [Some("b.tscn"), None]);
        assert_eq!(active, 1);
        // A scene the last session did not have goes last.
        let (entries, active) = restored_tabs(&last, "c.tscn", &files);
        assert_eq!(entries.len(), 3);
        assert_eq!(active, 2);
    }

    #[test]
    fn keeps_the_sessions_of_other_projects() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessions.json");
        let one = Session { tabs: vec!["a.tscn".into()], active: "a.tscn".into(), scripts: vec!["a.gd".into()], script: Some("a.gd".into()) };
        let two = Session { tabs: vec!["b.tscn".into(), "c.tscn".into()], active: "c.tscn".into(), ..Session::default() };
        write_session(&path, "/one", &one).unwrap();
        write_session(&path, "/two", &two).unwrap();
        let sessions = read_sessions(&path);
        assert_eq!(sessions.projects.get("/one"), Some(&one));
        assert_eq!(sessions.projects.get("/two"), Some(&two));
        let (_dir, files) = project();
        let root = files.root().to_string_lossy().into_owned();
        let lines = |scripts: &[&str]| scripts.iter().map(|script| (format!("res://{script}"), [3].into())).collect::<crate::debugger::Lines>();
        write_breakpoints(&path, &root, &lines(&["a.tscn", "gone.gd"])).unwrap();
        write_session(&path, "/one", &two).unwrap();
        assert_eq!(breakpoints(Some(&path), &files), lines(&["a.tscn"]), "a script that is gone has none");
        assert_eq!(read_sessions(&path).projects.len(), 2);
    }
}
