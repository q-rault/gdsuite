//! The Import panel: how Godot imports the file chosen in Fichiers. Godot
//! lists the settings from the text of its `.import`. The edits wait, with
//! their own undo, until Réimporter: a separate Godot then imports the
//! preview's copy, and only what it accepted goes to the project.

use crate::files::hit_point;
use crate::launch::Process;
use crate::project::text::{self, Change};
use crate::properties::{NodeProperty, flatten};
use crate::external::{self, Stamps};
use crate::{ReloadAction, Workbench, icons, layout::Panel, theme};
use crate::system::PathText as _;
use gpui::{Context, Div, MouseButton, ScrollHandle, div, prelude::*, px, rgb};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::time::{Duration, SystemTime};

/// The names of import settings, among those of the inspector's properties.
pub(crate) const PREFIX: &str = "import:";
/// The inspector section that stands for them.
pub(crate) const IMPORT: usize = usize::MAX - 1;
/// The files Godot imports, when none of its importers saw them yet.
const IMPORTED: &[&str] = &[
    "bmp", "dds", "exr", "hdr", "jpeg", "jpg", "ktx", "png", "svg", "tga", "webp", "wav", "ogg", "mp3", "ttf", "ttc", "otf", "otc", "woff", "woff2", "pfb",
    "pfm", "fnt", "font", "glb", "gltf", "fbx", "blend", "dae", "obj", "csv",
];

/// One edit: the entries it writes, and the order Godot gives them.
#[derive(Clone, Debug, Default)]
struct Step {
    /// Where it was made, the part of the model included: undoing it goes back there.
    part: String,
    content: bool,
    changes: Vec<Change>,
    order: Vec<String>,
}

/// The edits of a file that wait for Réimporter. They hold entries, not the
/// whole text: they still fit if the `.import` changes meanwhile.
#[derive(Clone, Debug, Default)]
struct Draft {
    steps: Vec<Step>,
    undone: Vec<Step>,
}

impl Draft {
    fn text(&self, base: &str) -> Result<String, String> {
        self.steps.iter().try_fold(base.to_owned(), |text, step| text::apply(&text, &step.changes, &step.order))
    }
}

#[derive(Deserialize)]
pub(crate) struct ImportList {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    importer: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    properties: Vec<NodeProperty>,
    #[serde(default)]
    elements: Vec<Part>,
}

/// A node, a mesh, a material or an animation of a 3D model.
#[derive(Deserialize)]
pub(crate) struct Part {
    /// What the file calls it, `nodes/PATH:Skeleton`.
    pub(crate) key: String,
    name: String,
    icon: String,
    depth: usize,
    /// Godot finds its settings again by its name.
    editable: bool,
    changed: bool,
    pub(crate) skipped: bool,
}

impl Part {
    fn icon(&self) -> &str {
        if icons::path(&self.icon).is_some() { &self.icon } else { "Node3D" }
    }
}

#[derive(Deserialize)]
pub(crate) struct ImportEdit {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    changes: Vec<Change>,
    #[serde(default)]
    order: Vec<String>,
}

/// A Godot that imports the preview's copy.
struct Job {
    process: Process,
    file: PathBuf,
    /// The project's `.import` it started from, and the preview's.
    before: Option<String>,
    copy: Option<String>,
    /// The edits it imports.
    steps: usize,
    done: Option<bool>,
    /// The files of the preview's copy and the time, when a model may write some.
    files: Option<(Stamps, SystemTime)>,
}

#[derive(Default)]
pub struct Imports {
    /// The file shown, from the project folder.
    pub(crate) file: Option<PathBuf>,
    listed: bool,
    pending: Option<u64>,
    /// What the panel says in place of the settings.
    message: Option<String>,
    /// Godot can import the file, and has not yet.
    fresh: bool,
    importer: String,
    title: String,
    properties: Vec<NodeProperty>,
    /// The panel lists the parts of a model.
    pub(crate) content: bool,
    pub(crate) parts: Vec<Part>,
    /// The part whose settings show, or nothing for those of the whole file.
    pub(crate) part: String,
    part_rows: ScrollHandle,
    drafts: HashMap<PathBuf, Draft>,
    job: Option<Job>,
    /// Files changed by another program are being imported.
    pub(crate) outside: bool,
    /// The last click was in the panel: undo is the panel's.
    active: bool,
    rows: ScrollHandle,
}

impl Imports {
    pub(crate) fn properties(&self) -> impl Iterator<Item = &NodeProperty> {
        self.properties.iter()
    }

    pub(crate) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn importing(&self) -> bool {
        self.job.is_some() || self.outside
    }

    pub(crate) fn leave(&mut self) {
        self.active = false;
    }

    /// Files changed place, or went: the edits that wait follow them.
    pub(crate) fn follow(&mut self, target: impl Fn(&Path) -> Option<PathBuf>) {
        self.drafts = std::mem::take(&mut self.drafts).into_iter().map(|(file, draft)| (target(&file).unwrap_or(file), draft)).collect();
        if let Some(file) = &mut self.file
            && let Some(moved) = target(file)
        {
            *file = moved;
        }
        self.listed = false;
    }

    /// Godot stopped before it answered.
    pub(crate) fn ask_again(&mut self) {
        self.pending = None;
        self.listed = false;
    }

    pub(crate) fn forget(&mut self, gone: &Path) {
        self.drafts.retain(|file, _| !file.starts_with(gone));
        if self.file.as_ref().is_some_and(|file| file.starts_with(gone)) {
            self.file = None;
        }
        self.listed = false;
    }

    fn draft(&self) -> Option<&Draft> {
        self.drafts.get(self.file.as_ref()?)
    }

    /// Whether the importer knows the parts of the file.
    fn is_model(&self) -> bool {
        matches!(self.importer.as_str(), "scene" | "animation_library")
    }

    /// The files whose new settings wait for a reimport.
    pub(crate) fn unapplied(&self) -> usize {
        self.drafts.values().filter(|draft| !draft.steps.is_empty()).count()
    }

    fn edited(&self) -> bool {
        self.draft().is_some_and(|draft| !draft.steps.is_empty())
    }
}

pub(crate) fn beside(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".import");
    name.into()
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn can_import(file: &Path) -> bool {
    file.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| IMPORTED.contains(&extension.to_ascii_lowercase().as_str()))
}

/// Where Godot notes that a file is imported: without it, it imports again.
pub(crate) fn forget_mark(preview: &Path, import: &Path) {
    if let Some(mark) = std::fs::read_to_string(preview.join(import)).ok().and_then(|text| mark(&text)) {
        let _ = std::fs::remove_file(preview.join(mark));
    }
}

/// The files Godot wrote in the preview's copy during an import, such as a mesh
/// or an animation with a file of its own, go to the project.
fn bring(preview: &Path, root: &Path, own: &Path, before: &(Stamps, SystemTime)) -> io::Result<Vec<PathBuf>> {
    let import = |file: &Path| file.extension().is_some_and(|extension| extension == "import");
    let mut found = Vec::new();
    for (file, stamp) in external::stamps(preview) {
        let target = root.join(&file);
        let known = before.0.get(&file);
        // Godot may complete the settings of other files: only those of a new file come.
        if known == Some(&stamp) || file == own || (import(&file) && (known.is_some() || target.exists())) || external::same(&preview.join(&file), &target) {
            continue;
        }
        // Another program wrote it meanwhile.
        if std::fs::metadata(&target).and_then(|data| data.modified()).is_ok_and(|time| time > before.1) {
            continue;
        }
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::copy(preview.join(&file), &target)?;
        found.push(file);
    }
    Ok(found)
}

fn mark(import: &str) -> Option<PathBuf> {
    let files = text::value(import, "deps/dest_files")?;
    let first = files.split('"').find_map(|part| part.strip_prefix("res://.godot/imported/"))?;
    // tiles.png-0123abcd.s3tc.ctex and tiles.png-0123abcd.md5.
    let (stem, rest) = first.rsplit_once('-')?;
    let hash = rest.split('.').next()?;
    (!stem.contains('/')).then(|| Path::new(".godot/imported").join(format!("{stem}-{hash}.md5")))
}

impl Workbench {
    fn import_text(&self, file: &Path) -> Result<Option<String>, String> {
        let failed = |error: io::Error| format!("Impossible de lire les réglages d’import de {}. {error}", file.slashed());
        // The preview imported the files that Godot never opened in the project.
        match read(&self.files.root().join(beside(file))).map_err(failed)? {
            Some(text) => Ok(Some(text)),
            None => read(&self.preview.join(beside(file))).map_err(failed),
        }
    }

    /// The panel shows the file chosen in Fichiers, and reads it again when it comes back.
    pub(crate) fn follow_import(&mut self) {
        if !self.panel_shown(Panel::Import) {
            self.imports.listed = false;
            return;
        }
        let chosen = self.selected_file().filter(|file| self.imports.file.as_ref() != Some(file) && self.files.root().join(file).is_file());
        if let Some(file) = chosen {
            if self.properties.pending_edit.is_some() || self.imports.pending.is_some() {
                return;
            }
            self.drop_import_input();
            self.imports.file = Some(file);
            self.imports.properties.clear();
            self.imports.title.clear();
            self.imports.importer.clear();
            self.imports.parts.clear();
            self.imports.part.clear();
            self.imports.part_rows.set_offset(gpui::Point::default());
            self.imports.rows.set_offset(gpui::Point::default());
            self.imports.listed = false;
        }
        if !self.imports.listed && self.imports.pending.is_none() {
            self.list_import();
        }
    }

    fn list_import(&mut self) {
        self.imports.listed = true;
        self.imports.message = None;
        self.imports.fresh = false;
        let Some(file) = self.imports.file.clone() else { return };
        match self.draft_text(&file) {
            Ok(Some(text)) => self.imports.pending = self.ask_project("import_list", json!({ "path": file, "text": text, "content": self.imports.content, "item": self.imports.part })),
            Ok(None) => {
                self.imports.properties.clear();
                self.imports.title.clear();
                self.imports.fresh = can_import(&file);
                self.imports.message = Some(
                    if self.imports.fresh { "Godot n’a pas encore importé ce fichier." } else { "Godot lit ce fichier tel quel : il n’a pas de réglages d’import." }.into(),
                );
            }
            Err(error) => {
                self.imports.properties.clear();
                self.imports.message = Some(error);
            }
        }
    }

    /// The `.import` with the edits that wait.
    fn draft_text(&self, file: &Path) -> Result<Option<String>, String> {
        let Some(base) = self.import_text(file)? else { return Ok(None) };
        self.imports.drafts.get(file).map_or(Ok(base.clone()), |draft| draft.text(&base)).map(Some)
    }

    pub(crate) fn on_import_list(&mut self, message: ImportList) {
        if self.imports.pending != Some(message.request) {
            return;
        }
        self.imports.pending = None;
        self.values.settle();
        // The model lost this part: the panel goes back to the whole file.
        if message.error.is_some() && !self.imports.part.is_empty() {
            self.imports.part.clear();
            self.imports.listed = false;
        }
        self.imports.message = message.error;
        if self.imports.message.is_none() && message.properties.is_empty() {
            self.imports.message = Some("Cet import n’a pas de réglages.".into());
        }
        self.imports.importer = message.importer;
        self.imports.title = message.title;
        self.imports.properties = message.properties;
        self.imports.parts = message.elements;
    }

    fn drop_import_input(&mut self) {
        if matches!(self.number_input.as_ref().map(|input| input.target), Some(crate::inspector::InputTarget::NodeProperty(IMPORT, ..) | crate::inspector::InputTarget::NodePropertyText(IMPORT, _))) {
            self.number_input = None;
        }
    }

    /// Shows the settings of a part of the model, or of the whole file.
    fn choose_part(&mut self, key: &str) {
        // An answer about the part before is ignored, but an edit ends first.
        if self.properties.pending_edit.is_some() {
            return;
        }
        self.drop_import_input();
        if self.imports.part != key {
            self.imports.rows.set_offset(gpui::Point::default());
            self.properties.choosing = None;
        }
        self.imports.part = key.to_owned();
        self.list_import();
    }

    /// The list of the parts takes the place of the settings, or gives it back.
    fn show_content(&mut self, shown: bool) {
        if self.properties.pending_edit.is_some() {
            return;
        }
        self.imports.content = shown;
        self.choose_part("");
    }

    /// Asks Godot for the entries an edit writes: `{property, value}` or `{preset}`.
    fn ask_import_edit(&mut self, mut payload: Value) -> Result<(), String> {
        if self.properties.pending_edit.is_some() || self.imports.pending.is_some() || self.imports.importing() {
            return Err("Une modification est déjà en cours.".into());
        }
        let file = self.imports.file.clone().ok_or("Choisissez un fichier.")?;
        let text = self.draft_text(&file)?.ok_or("Ce fichier n’a plus de réglages d’import.")?;
        payload["path"] = json!(file);
        payload["text"] = json!(text);
        payload["item"] = json!(self.imports.part);
        self.properties.pending_edit = self.ask_project("import_edit", payload);
        Ok(())
    }

    pub(crate) fn edit_import(&mut self, name: &str, value: Value) -> Result<(), String> {
        self.ask_import_edit(json!({ "property": name, "value": value }))
    }

    pub(crate) fn on_import_edit(&mut self, message: ImportEdit) {
        if self.properties.pending_edit != Some(message.request) {
            return;
        }
        self.properties.pending_edit = None;
        match (message.error, self.imports.file.clone()) {
            (Some(error), _) => {
                self.values.settle();
                self.status = error;
            }
            (None, Some(file)) => {
                let draft = self.imports.drafts.entry(file).or_default();
                draft.steps.push(Step { part: self.imports.part.clone(), content: self.imports.content, changes: message.changes, order: message.order });
                draft.undone.clear();
                self.status = "Réglage d’import modifié · Réimporter pour l’appliquer.".into();
            }
            (None, None) => {}
        }
        self.list_import();
    }

    pub(crate) fn import_active(&self) -> bool {
        self.imports.active && self.panel_shown(Panel::Import)
    }

    pub(crate) fn import_history(&mut self, redo: bool) {
        if self.properties.pending_edit.is_some() || self.imports.pending.is_some() || self.imports.importing() {
            return;
        }
        let draft = self.imports.file.as_ref().and_then(|file| self.imports.drafts.get_mut(file));
        let step = draft.and_then(|draft| {
            let (from, to) = if redo { (&mut draft.undone, &mut draft.steps) } else { (&mut draft.steps, &mut draft.undone) };
            from.pop().map(|step| {
                let place = (step.part.clone(), step.content);
                to.push(step);
                place
            })
        });
        self.status = match (step.is_some(), redo) {
            (true, false) => "Réglage d’import annulé.",
            (true, true) => "Réglage d’import rétabli.",
            (false, false) => "Rien à annuler dans les réglages d’import.",
            (false, true) => "Rien à rétablir dans les réglages d’import.",
        }
        .into();
        if let Some((part, content)) = step {
            self.imports.content = content;
            self.choose_part(&part);
            return;
        }
        self.list_import();
    }

    /// Imports the file shown in the preview's copy, with a Godot of its own.
    pub(crate) fn reimport(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.imports.importing() || self.properties.pending_edit.is_some() || self.imports.pending.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        let file = self.imports.file.clone().ok_or("Choisissez un fichier.")?;
        let failed = |error: io::Error| format!("Impossible de réimporter {}. {error}", file.slashed());
        let source = self.files.absolute(&file).map_err(failed)?;
        let before = read(&self.files.root().join(beside(&file))).map_err(failed)?;
        let target = self.preview.join(beside(&file));
        let copy = read(&target).map_err(failed)?;
        let text = self.draft_text(&file)?;
        // Another program may have changed the picture, the model or the sound.
        std::fs::copy(source, self.preview.join(&file)).map_err(failed)?;
        if let Some(text) = &text {
            std::fs::write(&target, text).map_err(failed)?;
            for mark in [Some(text), copy.as_ref()].into_iter().flatten().filter_map(|import| mark(import)) {
                let _ = std::fs::remove_file(self.preview.join(mark));
            }
        }
        let files = self.imports.is_model().then(|| (external::stamps(&self.preview), SystemTime::now()));
        let mut command = ProcessCommand::new(self.launcher.godot());
        command.current_dir(&self.preview).args(["--headless", "--import", "--path"]).arg(&self.preview);
        let process = Process::start(command, &self.output.stream).map_err(failed)?;
        let steps = self.imports.drafts.get(&file).map_or(0, |draft| draft.steps.len());
        self.status = format!("Réimportation de {}…", file.slashed());
        self.imports.job = Some(Job { process, file, before, copy, steps, done: None, files });
        cx.spawn(async move |entity, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let running = entity.update(cx, |this, cx| {
                    this.advance_import();
                    if this.output.stream.take_pending() {
                        this.output.follow_launch();
                    }
                    cx.notify();
                    this.imports.importing()
                });
                if !running.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        Ok(())
    }

    fn advance_import(&mut self) {
        let Some(job) = &mut self.imports.job else { return };
        if job.done.is_none() {
            job.done = match job.process.poll() {
                Ok(status) => status.map(|status| status.success()),
                Err(_) => Some(false),
            };
        }
        // The scene loads again after the import: an edit under way ends first.
        let Some(success) = job.done.filter(|_| !self.busy() && self.properties.pending_edit.is_none() && self.pending_edit.is_none()) else { return };
        let job = self.imports.job.take().expect("active import");
        if let Err(error) = self.finish_import(&job, success) {
            self.output.stream.note(true, error.clone());
            self.status = error;
        }
        self.imports.listed = false;
    }

    fn finish_import(&mut self, job: &Job, success: bool) -> Result<(), String> {
        let name = job.file.slashed();
        let target = self.preview.join(beside(&job.file));
        let imported = read(&target).ok().flatten().filter(|text| success && text::value(text, "remap/valid") != Some("false"));
        let Some(imported) = imported else {
            let _ = match &job.copy {
                Some(copy) => std::fs::write(&target, copy),
                None => std::fs::remove_file(&target),
            };
            return Err(format!("Godot n’a pas pu importer {name}. Le projet n’a pas changé. Le détail est dans la Sortie."));
        };
        let failed = |error: io::Error| format!("Impossible d’enregistrer les réglages d’import de {name}. {error}");
        let path = self.files.root().join(beside(&job.file));
        if read(&path).map_err(failed)? != job.before {
            return Err(format!("Les réglages d’import de {name} ont changé entre-temps. Rien n’a été écrit : réimportez."));
        }
        if job.before.as_ref() != Some(&imported) {
            std::fs::write(&path, &imported).map_err(failed)?;
        }
        if let Some(draft) = self.imports.drafts.get_mut(&job.file) {
            draft.steps.drain(..job.steps.min(draft.steps.len()));
            draft.undone.clear();
        }
        let status = format!("{name} réimporté.");
        self.status = status.clone();
        if let Some(files) = &job.files {
            let brought = bring(&self.preview, self.files.root(), &beside(&job.file), files)
                .map_err(|error| format!("{name} est réimporté, mais un fichier qu’il a créé n’a pas pu être copié dans le projet. {error}"))?;
            if !brought.is_empty() {
                self.follow_brought(&brought);
            }
        }
        self.previews.refresh();
        self.previews.forget_items();
        let uid = text::value(&imported, "remap/uid").unwrap_or_default().trim_matches('"').to_owned();
        if !uid.is_empty() {
            self.revival.register(&uid, &format!("res://{name}"));
        }
        self.send_command(&format!("reimported {}", json!({ "path": format!("res://{name}"), "uid": uid })))
            .map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        let paths = self.selected_paths.to_vec();
        self.stage_reload(self.document.text(), &paths, None, &self.document.files())
            .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Files { status }))
    }

    // The panel.

    pub(crate) fn import_rows(&self) -> Vec<(usize, &NodeProperty)> {
        let mut rows = Vec::new();
        flatten(&self.imports.properties, 0, &self.properties.expanded, &self.ramps, &mut rows);
        rows
    }

    pub(crate) fn import_panel(&self, cx: &mut Context<Self>) -> Div {
        let imports = &self.imports;
        let idle = !imports.importing() && self.properties.pending_edit.is_none();
        let point = |name: &str, cx: &mut Context<Self>| {
            let name = format!("import:{name}");
            let entity = cx.entity();
            self.verify.is_some().then(|| {
                hit_point(move |point, cx| {
                    entity.update(cx, |this, _| {
                        this.properties.verify_points.insert(name.clone(), point);
                    });
                })
            })
        };
        let draft = imports.draft();
        let history = theme::tool_group().children([false, true].map(|redo| {
            let enabled = idle && draft.is_some_and(|draft| if redo { !draft.undone.is_empty() } else { !draft.steps.is_empty() });
            let icon = if redo { format!("{}.mirrored", icons::UNDO) } else { icons::UNDO.to_owned() };
            theme::icon_action(&icon, enabled)
                .id(if redo { "import-redo" } else { "import-undo" })
                .size(theme::tall(24.))
                .relative()
                .tooltip(theme::hint(if redo { "Rétablir un réglage d’import" } else { "Annuler un réglage d’import" }))
                .children(point(if redo { "redo" } else { "undo" }, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.import_history(redo);
                        cx.notify();
                    }),
                )
        }));
        let panel = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::surface(true)))
            // Before the controls inside: they may open a field or start an edit.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.imports.active = true))
            .child(self.pane_header(Panel::Import, "", Some([history, theme::tool_group()]), cx));
        let note = |text: String| div().p_2().text_size(theme::text(12.)).text_color(rgb(theme::get().muted)).child(text);
        let Some(file) = &imports.file else {
            return panel.child(note("Choisissez une image, un modèle ou un son dans Fichiers.".into()));
        };
        let edited = imports.edited();
        let title = if imports.title.is_empty() { String::new() } else { format!("{} · ", imports.title) };
        let state = if imports.importing() {
            "réimportation en cours…"
        } else if edited {
            "modifié, à réimporter"
        } else {
            "à jour"
        };
        let presets = (imports.importer == "texture" && !imports.properties.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(div().text_size(theme::text(11.)).text_color(rgb(theme::get().muted)).child("Préréglage"))
                .children([("2D", "2d"), ("3D", "3d"), ("Automatique", "auto")].map(|(label, preset)| {
                    theme::action(label, idle)
                        .relative()
                        .h(theme::tall(20.))
                        .px_1()
                        .text_size(theme::text(11.))
                        .children(point(preset, cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.number_input = None;
                                if let Err(error) = this.ask_import_edit(json!({ "preset": preset })) {
                                    this.status = error;
                                }
                                cx.notify();
                            }),
                        )
                }))
        });
        let head = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(rgb(theme::get().border))
            .child(div().truncate().text_size(theme::text(12.)).child(file.file_name().unwrap_or_default().to_string_lossy().into_owned()))
            .when(!imports.title.is_empty(), |head| {
                head.child(
                    div()
                        .text_size(theme::text(11.))
                        .text_color(rgb(if edited { theme::get().warning } else { theme::get().muted }))
                        .child(format!("{title}{state}")),
                )
            })
            .children(presets);
        let model = imports.is_model() && !imports.title.is_empty();
        let way = model.then(|| self.import_way(idle, cx));
        let list = model && imports.content && imports.part.is_empty();
        let mut rows = div().id("import-settings").flex_1().min_h_0().overflow_y_scroll().track_scroll(&imports.rows).p_1().flex().flex_col().gap_1();
        let mut heading = String::new();
        for (index, (depth, property)) in self.import_rows().into_iter().enumerate() {
            if property.group != heading {
                heading.clone_from(&property.group);
                rows = rows.children((!heading.is_empty()).then(|| {
                    div().flex_none().px_1().pt_1().text_size(theme::text(10.)).text_color(rgb(theme::get().disabled)).child(heading.clone())
                }));
            }
            rows = rows.child(self.property_row(IMPORT, index, depth, property, cx).flex_none());
        }
        let button = (imports.fresh || !imports.properties.is_empty()).then(|| {
            let label = if imports.fresh { "Importer" } else { "Réimporter" };
            let button = if idle { theme::control(label, edited || imports.fresh) } else { theme::action(label, false) };
            div().flex().flex_none().p_1().border_t_1().border_color(rgb(theme::get().border)).child(
                button.relative().w_full().justify_center().children(point("reimport", cx)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.number_input = None;
                        if let Err(error) = this.reimport(cx) {
                            this.status = error;
                        }
                        cx.notify();
                    }),
                ),
            )
        });
        let rows = if list { self.import_parts(cx) } else { rows };
        panel.child(head).children(way).children(imports.message.clone().map(note)).child(rows).children(button).child(self.value_mouse(cx))
    }

    /// The way in and out of the parts of a model.
    fn import_way(&self, idle: bool, cx: &mut Context<Self>) -> Div {
        let imports = &self.imports;
        let palette = theme::get();
        let small = |label: &str, name: &'static str, cx: &mut Context<Self>| {
            theme::action(label.to_owned(), idle).id(name).relative().flex_none().h(theme::tall(20.)).px_1().text_size(theme::text(11.)).children(self.property_point(format!("import:{name}"), cx))
        };
        let line = div().flex().flex_none().items_center().gap_1().px_1().py_1().border_b_1().border_color(rgb(palette.border));
        let way = |label: &str, shown: bool, cx: &mut Context<Self>| {
            small(label, "content", cx).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.show_content(shown);
                    cx.notify();
                }),
            )
        };
        if !imports.content {
            return line.child(way("Contenu du modèle ›", true, cx).tooltip(theme::hint("Régler un nœud, un maillage, un matériau ou une animation du modèle")));
        }
        if let Some(part) = imports.parts.iter().find(|part| part.key == imports.part) {
            let title = div().flex().min_w_0().flex_1().items_center().gap_1().text_size(theme::text(12.)).child(theme::icon(part.icon(), palette.muted).size(px(14.)).flex_none());
            return line.child(way("‹ Contenu", true, cx)).child(title.child(div().min_w_0().truncate().child(part.name.clone())));
        }
        let own = [("Maillages", "meshes"), ("Animations", "animations")].map(|(label, kind)| {
            let any = imports.parts.iter().any(|part| part.editable && part.key.split_once('/').is_some_and(|(found, _)| found == kind));
            any.then(|| {
                small(label, kind, cx).tooltip(theme::hint("Donner à chacun un fichier .res à côté du modèle")).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(error) = this.ask_import_edit(json!({ "save_all": kind })) {
                            this.status = error;
                        }
                        cx.notify();
                    }),
                )
            })
        });
        let any = own.iter().any(Option::is_some);
        line.flex_wrap()
            .child(way("‹ Réglages du modèle", false, cx))
            .children(any.then(|| div().pl_1().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child("Enregistrer à part :")))
            .children(own.into_iter().flatten())
    }

    /// The nodes of a model, with their meshes, materials and animations.
    fn import_parts(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let palette = theme::get();
        let rows = self.imports.parts.iter().enumerate().map(|(index, part)| {
            let dim = part.skipped || !part.editable;
            let key = part.key.clone();
            let note = if part.skipped {
                Some("Ce nœud n’est pas importé, ou un nœud au-dessus de lui.")
            } else if part.editable {
                None
            } else if key.starts_with("nodes/") {
                Some("Une bibliothèque d’animations ne garde pas ce nœud.")
            } else {
                Some("Sans nom dans le modèle, Godot ne retrouverait pas ses réglages.")
            };
            div()
                .id(("import-part", index))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .h(theme::tall(20.))
                .px_1()
                .pl(px(4. + part.depth as f32 * 12.))
                .text_size(theme::text(12.))
                .text_color(rgb(if dim { palette.disabled } else { palette.text }))
                .children(note.map(theme::hint).map(|hint| div().id("note").absolute().inset_0().tooltip(hint)))
                .children(self.property_point(format!("part:{key}"), cx))
                .child(theme::icon(part.icon(), if dim { palette.disabled } else { palette.muted }).size(px(14.)).flex_none())
                .child(div().min_w_0().flex_1().truncate().child(part.name.clone()))
                .children(part.changed.then(|| theme::dot(palette.accent)))
                .when(part.editable, |row| {
                    row.hover(|style| style.bg(rgb(palette.hover))).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.choose_part(&key);
                            cx.notify();
                        }),
                    )
                })
        });
        div().id("import-parts").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.imports.part_rows).p_1().flex().flex_col().children(rows)
    }

    /// Puts the row of a part of the model in view, for the tests.
    pub(crate) fn scroll_to_part(&self, key: &str) {
        let place = self.imports.parts.iter().position(|part| part.key == key).unwrap_or_else(|| panic!("{key} is not listed"));
        self.imports.part_rows.scroll_to_item(place);
    }

    /// Puts the row of an option at the top of the panel, for the tests.
    pub(crate) fn scroll_to_import(&self, option: &str) {
        let (mut heading, mut place) = ("", 0);
        for property in &self.imports.properties {
            if property.group != heading {
                heading = &property.group;
                place += usize::from(!heading.is_empty());
            }
            if property.name.strip_prefix(PREFIX) == Some(option) {
                self.imports.rows.scroll_to_top_of_item(place);
                return;
            }
            place += 1;
        }
        panic!("{option} is not listed");
    }

    /// The file chosen in Fichiers, shown in the panel.
    pub(crate) fn show_import(&mut self, cx: &mut Context<Self>) {
        self.reveal_panel(Panel::Import, cx);
        self.follow_import();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMPORT: &str = "[remap]\n\nimporter=\"texture\"\nvalid=false\n\n[deps]\n\nsource_file=\"res://a-b.png\"\ndest_files=[\"res://.godot/imported/a-b.png-0123abcd.s3tc.ctex\"]\n\n[params]\n\ncompress/mode=0\nmipmaps/generate=false\n";

    fn step(name: &str, after: &str) -> Step {
        let change = Change { name: format!("params/{name}"), after: Some(after.into()), ..Default::default() };
        Step { changes: vec![change], order: ["compress/mode", "compress/high_quality", "mipmaps/generate"].map(Into::into).to_vec(), ..Default::default() }
    }

    #[test]
    fn edits_fit_a_file_that_changed_meanwhile() {
        let draft = Draft { steps: vec![step("compress/mode", "compress/mode=2"), step("compress/high_quality", "compress/high_quality=true")], undone: Vec::new() };
        let edited = draft.text(IMPORT).unwrap();
        assert_eq!(edited, IMPORT.replace("compress/mode=0\n", "compress/mode=2\ncompress/high_quality=true\n"));
        let elsewhere = IMPORT.replace("generate=false", "generate=true");
        assert_eq!(draft.text(&elsewhere).unwrap(), edited.replace("generate=false", "generate=true"));
    }

    #[test]
    fn finds_what_godot_noted_of_an_import() {
        assert_eq!(mark(IMPORT).unwrap(), Path::new(".godot/imported/a-b.png-0123abcd.md5"));
        assert_eq!(text::value(IMPORT, "remap/valid"), Some("false"));
        assert_eq!(mark("[deps]\n\ndest_files=[]\n"), None);
        assert!(can_import(Path::new("a/B.PNG")) && !can_import(Path::new("a/stage.tscn")));
    }

    #[test]
    fn files_godot_wrote_go_to_the_project() {
        let folder = std::env::temp_dir().join(format!("workbench-bring-{}", std::process::id()));
        let (preview, root) = (folder.join("preview"), folder.join("project"));
        let write = |base: &Path, file: &str, text: &str| {
            std::fs::create_dir_all(base.join(file).parent().unwrap()).unwrap();
            std::fs::write(base.join(file), text).unwrap();
        };
        for base in [&preview, &root] {
            write(base, "a/model.glb.import", "old");
            write(base, "a/other.png.import", "old");
            write(base, "a/walk.res", "old");
        }
        let before = (external::stamps(&preview), SystemTime::now());
        write(&preview, "a/model.glb.import", "its own");
        write(&preview, "a/other.png.import", "completed by Godot");
        write(&preview, "a/walk.res", "new walk");
        write(&preview, "a/parts/body.res", "body");
        write(&preview, "a/skin.png", "skin");
        write(&preview, "a/skin.png.import", "settings");
        let brought = bring(&preview, &root, Path::new("a/model.glb.import"), &before).unwrap();
        assert_eq!(brought, ["a/parts/body.res", "a/skin.png", "a/skin.png.import", "a/walk.res"].map(PathBuf::from));
        let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
        assert_eq!((read("a/walk.res"), read("a/parts/body.res"), read("a/other.png.import")), ("new walk".into(), "body".into(), "old".into()));
        // A file written by another program since the import began stays.
        write(&preview, "a/walk.res", "a third walk");
        write(&root, "a/walk.res", "from Godot");
        assert_eq!(bring(&preview, &root, Path::new("a/model.glb.import"), &before).unwrap(), Vec::<PathBuf>::new());
        assert_eq!(read("a/walk.res"), "from Godot");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn edits_follow_a_moved_file() {
        let mut imports = Imports { file: Some("a/x.png".into()), ..Default::default() };
        imports.drafts.insert("a/x.png".into(), Draft { steps: vec![step("compress/mode", "compress/mode=2")], undone: Vec::new() });
        imports.follow(|file| file.strip_prefix("a").ok().map(|rest| Path::new("b").join(rest)));
        assert_eq!(imports.unapplied(), 1);
        assert!(imports.edited() && imports.file.as_deref() == Some(Path::new("b/x.png")));
        imports.forget(Path::new("b"));
        assert!(imports.drafts.is_empty() && imports.file.is_none());
    }
}
