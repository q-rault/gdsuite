//! The Export panel: the presets of `export_presets.cfg`, and the game they
//! give. Godot lists the presets from the text of the file, an edit changes
//! only its entry, and the user's own Godot exports the project. The secrets of a
//! preset stay in `.godot/export_credentials.cfg`: they follow their preset,
//! and the panel neither shows nor sends them.

mod panel;
mod presets;

use crate::launch::Process;
use crate::project::text::Change;
use crate::properties::{NodeProperty, flatten};
use crate::{Workbench, layout::Panel};
use gpui::{Context, ScrollHandle, Window};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::time::{Duration, SystemTime};
use std::{fs, io};

/// The names of export settings, among those of the inspector's properties.
pub(crate) const PREFIX: &str = "export:";
/// The inspector section that stands for them.
pub(crate) const EXPORT: usize = usize::MAX - 2;
const FILE: &str = "export_presets.cfg";
const SECRETS: &str = ".godot/export_credentials.cfg";

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct Preset {
    pub(crate) name: String,
    platform: String,
    pub(crate) runnable: bool,
    /// The file it exports, from the project folder.
    pub(crate) path: String,
    extension: String,
    /// Godot has this platform.
    known: bool,
    /// The version in the name of Godot's folder of templates.
    version: String,
    folder: PathBuf,
    /// The kinds of export without a template: `release`, `debug`.
    pub(crate) missing: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct ExportList {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    presets: Vec<Preset>,
    #[serde(default)]
    index: usize,
    #[serde(default)]
    platforms: Vec<String>,
    #[serde(default)]
    properties: Vec<NodeProperty>,
}

#[derive(Deserialize)]
pub(crate) struct ExportEdit {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    changes: Vec<Change>,
    #[serde(default)]
    order: Vec<String>,
    /// The text of a new preset.
    #[serde(default)]
    preset: Option<String>,
    /// The preset that goes.
    #[serde(default)]
    remove: Option<usize>,
}

/// A file before and after an edit. Without text, it does not exist.
#[derive(Clone, Debug)]
struct Written {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    Release,
    Debug,
    /// The files of the game without Godot.
    Pack,
}

impl Mode {
    fn argument(self) -> &'static str {
        match self {
            Self::Release => "--export-release",
            Self::Debug => "--export-debug",
            Self::Pack => "--export-pack",
        }
    }

    fn template(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Debug => "debug",
            Self::Pack => "",
        }
    }
}

/// The folder a file of templates opens in, which goes with the job.
struct Unpacked(PathBuf);

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

enum Work {
    Export { name: String, path: PathBuf, started: SystemTime },
    Install { from: Unpacked, folder: PathBuf, version: String },
}

#[derive(Default)]
pub struct Exports {
    pub(crate) presets: Vec<Preset>,
    platforms: Vec<String>,
    /// The preset shown.
    pub(crate) index: usize,
    listed: bool,
    pending: Option<u64>,
    message: Option<String>,
    properties: Vec<NodeProperty>,
    past: Vec<Vec<Written>>,
    future: Vec<Vec<Written>>,
    /// The file an edit started from, and the preset it copies.
    editing: Option<String>,
    copying: Option<usize>,
    /// The export to start once the path chosen for it is written.
    next: Option<Mode>,
    job: Option<(Process, Work)>,
    /// The last file exported.
    pub(crate) exported: Option<PathBuf>,
    /// The last click was in the panel: undo is the panel's.
    active: bool,
    advanced: bool,
    /// The platforms of a new preset are shown.
    adding: bool,
    pub(crate) search: String,
    lists: ScrollHandle,
    rows: ScrollHandle,
}

impl Exports {
    pub(crate) fn properties(&self) -> impl Iterator<Item = &NodeProperty> {
        self.properties.iter()
    }

    pub(crate) fn waiting(&self) -> bool {
        !self.listed || self.pending.is_some() || self.next.is_some()
    }

    /// Whether Godot still has to list the presets.
    #[cfg(feature = "testing")]
    pub(crate) fn listing(&self) -> bool {
        self.pending.is_some()
    }

    /// An export, or the installation of templates.
    pub(crate) fn working(&self) -> bool {
        self.job.is_some()
    }

    pub(crate) fn leave(&mut self) {
        self.active = false;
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

    pub(crate) fn preset(&self) -> Option<&Preset> {
        self.presets.get(self.index)
    }
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes every file, or none if another program changed one of them.
fn write(files: &[Written], back: bool) -> Result<(), String> {
    let sides = |file: &Written| if back { (file.after.clone(), file.before.clone()) } else { (file.before.clone(), file.after.clone()) };
    for file in files {
        let name = file.path.file_name().unwrap_or_default().to_string_lossy();
        if read(&file.path).ok() != Some(sides(file).0) {
            return Err(format!("{name} a changé entre-temps. Rien n’a été écrit."));
        }
    }
    for file in files {
        let done = match sides(file) {
            (from, to) if from == to => Ok(()),
            (_, Some(text)) => fs::write(&file.path, text),
            (_, None) => fs::remove_file(&file.path),
        };
        done.map_err(|error| format!("Impossible d’écrire {}. {error}", file.path.display()))?;
    }
    Ok(())
}

/// The path of a file from the project folder, with `../` outside of it, as Godot writes it.
fn from_project(root: &Path, file: &Path) -> String {
    let shared = root.components().zip(file.components()).take_while(|(a, b)| a == b).count();
    // Only `/` in common: on another disk, for example.
    if shared < 2 {
        return file.display().to_string();
    }
    let up = root.components().skip(shared).map(|_| Component::ParentDir);
    up.chain(file.components().skip(shared)).collect::<PathBuf>().display().to_string()
}

fn size(path: &Path) -> String {
    let Some(info) = fs::metadata(path).ok().filter(fs::Metadata::is_file) else { return String::new() };
    let kilobytes = info.len() as f64 / 1000.;
    let text = if kilobytes < 1000. { format!("{kilobytes:.0} Ko") } else { format!("{:.1} Mo", kilobytes / 1000.) };
    format!(" ({})", text.replace('.', ","))
}

/// Puts the templates in Godot's folder. The version in the file must be the one of this Godot.
fn install(from: &Path, folder: &Path, version: &str) -> Result<(), String> {
    let source = [from.join("templates"), from.to_path_buf()].into_iter().find(|folder| folder.join("version.txt").is_file());
    let source = source.ok_or("Ce fichier ne contient pas de modèles d’export de Godot.")?;
    let failed = |error: io::Error| format!("Impossible d’installer les modèles d’export. {error}");
    let found = fs::read_to_string(source.join("version.txt")).map_err(failed)?;
    if found.trim() != version {
        return Err(format!("Ces modèles sont ceux de Godot {}. Il faut ceux de Godot {version}.", found.trim()));
    }
    fs::create_dir_all(folder).map_err(failed)?;
    for entry in fs::read_dir(&source).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        fs::rename(entry.path(), folder.join(entry.file_name())).map_err(failed)?;
    }
    Ok(())
}

impl Workbench {
    /// Lists the presets when the panel shows, and forgets them when it goes:
    /// another program may change the file meanwhile.
    pub(crate) fn follow_export(&mut self, cx: &mut Context<Self>) {
        if !self.panel_shown(Panel::Export) {
            self.exports.listed = false;
            return;
        }
        if self.exports.pending.is_some() || self.properties.pending_edit.is_some() {
            return;
        }
        if !self.exports.listed {
            self.list_exports();
        } else if let Some(mode) = self.exports.next.take()
            && let Err(error) = self.start_export(mode, cx)
        {
            self.status = error;
        }
    }

    fn preset_file(&self) -> PathBuf {
        self.files.root().join(FILE)
    }

    pub(crate) fn list_exports(&mut self) {
        self.exports.listed = true;
        match read(&self.preset_file()) {
            Ok(text) => {
                let open: Vec<&String> = self.properties.expanded.iter().filter(|name| name.starts_with(PREFIX)).collect();
                let request = json!({ "text": text.unwrap_or_default(), "index": self.exports.index, "open": open });
                self.exports.pending = self.ask_project("export_list", request);
            }
            Err(error) => self.exports.message = Some(format!("Impossible de lire {FILE}. {error}")),
        }
    }

    pub(crate) fn on_export_list(&mut self, message: ExportList) {
        if self.exports.pending != Some(message.request) {
            return;
        }
        self.exports.pending = None;
        self.values.settle();
        self.exports.message = message.error;
        if self.exports.message.is_some() {
            self.exports.next = None;
            return;
        }
        self.exports.presets = message.presets;
        self.exports.index = message.index;
        self.exports.platforms = message.platforms;
        self.exports.properties = message.properties;
    }

    pub(crate) fn choose_preset(&mut self, index: usize) {
        if self.exports.index != index {
            self.exports.index = index;
            self.exports.exported = None;
            self.exports.rows.set_offset(gpui::Point::default());
            self.list_exports();
        }
    }

    /// Asks Godot for the entries an edit writes, from the file as it is now.
    fn ask_export(&mut self, command: &str, mut payload: Value) -> Result<(), String> {
        if self.properties.pending_edit.is_some() || self.exports.pending.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let text = read(&self.preset_file()).map_err(|error| format!("Impossible de lire {FILE}. {error}"))?;
        payload["text"] = json!(text.as_deref().unwrap_or_default());
        self.exports.editing = text;
        self.exports.copying = None;
        self.properties.pending_edit = self.ask_project(command, payload);
        Ok(())
    }

    pub(crate) fn edit_export(&mut self, name: &str, value: Value) -> Result<(), String> {
        self.ask_export("export_edit", json!({ "index": self.exports.index, "property": name, "value": value }))
    }

    pub(crate) fn add_preset(&mut self, platform: &str) -> Result<(), String> {
        self.exports.adding = false;
        self.ask_export("export_add", json!({ "platform": platform }))
    }

    fn copy_preset(&mut self) -> Result<(), String> {
        let index = self.exports.index;
        self.ask_export("export_add", json!({ "copy": index }))?;
        self.exports.copying = Some(index);
        Ok(())
    }

    fn remove_preset(&mut self) -> Result<(), String> {
        self.ask_export("export_remove", json!({ "index": self.exports.index }))
    }

    pub(crate) fn on_export_edit(&mut self, message: ExportEdit) {
        if self.properties.pending_edit != Some(message.request) {
            return;
        }
        self.properties.pending_edit = None;
        let before = self.exports.editing.take();
        if let Err(error) = self.finish_export_edit(message, before) {
            self.exports.next = None;
            self.values.settle();
            self.status = error;
        }
        self.list_exports();
    }

    fn finish_export_edit(&mut self, message: ExportEdit, before: Option<String>) -> Result<(), String> {
        if let Some(error) = message.error {
            return Err(error);
        }
        let path = self.files.root().join(SECRETS);
        let secrets = read(&path).map_err(|error| format!("Impossible de lire {SECRETS}. {error}"))?;
        let mut text = before.clone().unwrap_or_default();
        let mut kept = secrets.clone();
        // The new preset goes to the end, and shows.
        let last = self.exports.presets.len();
        if let Some(preset) = &message.preset {
            text = presets::append(&text, preset);
            if let (Some(from), Some(secrets)) = (self.exports.copying.take(), &secrets) {
                kept = Some(presets::copy(secrets, from, last));
            }
        }
        text = presets::apply(&text, &message.changes, &message.order)?;
        if let Some(index) = message.remove {
            text = presets::remove(&text, index);
            kept = secrets.as_ref().map(|secrets| presets::remove(secrets, index));
        }
        let mut files = vec![Written { path: self.preset_file(), before, after: Some(text) }];
        if kept != secrets {
            files.push(Written { path, before: secrets, after: kept });
        }
        files.retain(|file| file.before != file.after);
        write(&files, false)?;
        if !files.is_empty() {
            self.exports.past.push(files);
            self.exports.future.clear();
        }
        if message.preset.is_some() {
            self.exports.index = last;
            self.exports.rows.set_offset(gpui::Point::default());
        }
        self.exports.exported = None;
        self.status = format!("{FILE} enregistré.");
        Ok(())
    }

    pub(crate) fn export_active(&self) -> bool {
        self.exports.active && self.panel_shown(Panel::Export)
    }

    pub(crate) fn export_history(&mut self, redo: bool) {
        if self.properties.pending_edit.is_some() || self.exports.pending.is_some() {
            return;
        }
        let Some(files) = (if redo { self.exports.future.pop() } else { self.exports.past.pop() }) else {
            self.status = if redo { "Rien à rétablir dans les préréglages." } else { "Rien à annuler dans les préréglages." }.into();
            return;
        };
        match write(&files, !redo) {
            Ok(()) => {
                self.status = if redo { "Préréglage rétabli." } else { "Préréglage annulé." }.into();
                if redo { self.exports.past.push(files) } else { self.exports.future.push(files) }
            }
            Err(error) => {
                // The file is another one now: its earlier steps no longer fit.
                self.exports.past.clear();
                self.exports.future.clear();
                self.status = error;
            }
        }
        self.list_exports();
    }

    // The exports.

    /// Asks where the game goes, then exports it there if `mode` says so.
    fn choose_export_path(&mut self, mode: Option<Mode>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preset) = self.exports.preset().cloned() else { return };
        let root = self.files.root().to_path_buf();
        let old = root.join(&preset.path);
        let folder = old.parent().filter(|folder| !preset.path.is_empty() && folder.is_dir()).unwrap_or(&root).to_path_buf();
        let name = if preset.path.is_empty() {
            let name = if preset.platform == "Web" { "index".into() } else { root.file_name().unwrap_or_default().to_string_lossy() };
            format!("{name}.{}", preset.extension)
        } else {
            old.file_name().unwrap_or_default().to_string_lossy().into_owned()
        };
        let answer = cx.prompt_for_new_path(&folder, Some(&name));
        let index = self.exports.index;
        cx.spawn_in(window, async move |entity, cx| {
            if let Ok(Ok(Some(path))) = answer.await {
                let _ = entity.update(cx, |this, cx| {
                    let path = from_project(this.files.root(), &path);
                    if this.exports.index == index {
                        match this.edit_export("export:export_path", json!(path)) {
                            Ok(()) => this.exports.next = mode,
                            Err(error) => this.status = error,
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Exports the preset shown. Without a path yet, asks for it first.
    pub(crate) fn export(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let preset = self.exports.preset().ok_or("Ajoutez un préréglage.")?;
        if preset.missing.iter().any(|missing| missing == mode.template()) {
            return Err(format!("Les modèles d’export de Godot {} manquent pour {}.", preset.version, preset.platform));
        }
        if preset.path.is_empty() {
            self.choose_export_path(Some(mode), window, cx);
            return Ok(());
        }
        self.start_export(mode, cx)
    }

    fn start_export(&mut self, mode: Mode, cx: &mut Context<Self>) -> Result<(), String> {
        if self.exports.working() || self.launching() || self.busy() || self.properties.pending_edit.is_some() || self.exports.pending.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        let preset = self.exports.preset().cloned().ok_or("Ajoutez un préréglage.")?;
        if preset.path.is_empty() {
            return Err("Choisissez le fichier à exporter.".into());
        }
        if !self.save_for_run(cx) {
            return Ok(());
        }
        let mut path = self.files.root().join(&preset.path);
        if mode == Mode::Pack {
            path.set_extension("pck");
        }
        let folder = path.parent().ok_or("Choisissez le fichier à exporter.")?;
        fs::create_dir_all(folder).map_err(|error| format!("Impossible de créer {}. {error}", folder.display()))?;
        let mut command = ProcessCommand::new(self.launcher.user_godot());
        command.current_dir(self.files.root()).args(["--headless", "--path"]).arg(self.files.root()).arg(mode.argument()).arg(&preset.name).arg(&path);
        self.status = format!("Export de {}…", preset.name);
        self.exports.exported = None;
        self.exports_run(command, Work::Export { name: preset.name, path, started: SystemTime::now() }, cx)
    }

    /// Installs the templates of a `.tpz` where Godot's editor installs them.
    pub(crate) fn install_templates(&mut self, file: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        if self.exports.working() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        let preset = self.exports.preset().cloned().ok_or("Ajoutez un préréglage.")?;
        let all = preset.folder.parent().ok_or("Le dossier des modèles d’export est introuvable.")?;
        // On the same disk as Godot's folder: the files then move at once.
        let from = Unpacked(all.join(format!(".workbench-{}", std::process::id())));
        fs::create_dir_all(&from.0).map_err(|error| format!("Impossible de créer {}. {error}", from.0.display()))?;
        let mut command = ProcessCommand::new("/usr/bin/unzip");
        command.args(["-q", "-o"]).arg(file).arg("-d").arg(&from.0);
        self.status = "Installation des modèles d’export…".into();
        self.exports_run(command, Work::Install { from, folder: preset.folder, version: preset.version }, cx)
    }

    fn choose_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Installer".into()) };
        let answer = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |entity, cx| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = entity.update(cx, |this, cx| {
                    if let Err(error) = this.install_templates(&path, cx) {
                        this.status = error;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn exports_run(&mut self, command: ProcessCommand, work: Work, cx: &mut Context<Self>) -> Result<(), String> {
        let process = Process::start(command, &self.output.stream).map_err(|error| format!("Lancement impossible : {error}"))?;
        self.output.stream.note(false, self.status.clone());
        self.exports.job = Some((process, work));
        cx.spawn(async move |entity, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let running = entity.update(cx, |this, cx| {
                    this.advance_export(cx);
                    if this.output.stream.take_pending() {
                        this.output.follow_launch();
                    }
                    cx.notify();
                    this.exports.working()
                });
                if !running.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        Ok(())
    }

    /// Its process and its files go with it.
    #[cfg(feature = "testing")]
    pub(crate) fn end_export(&mut self) {
        self.exports.job = None;
    }

    fn stop_export(&mut self) {
        // Its process and its files go with it.
        if self.exports.job.take().is_some() {
            self.status = "Arrêté.".into();
            self.output.stream.note(false, self.status.clone());
        }
    }

    fn advance_export(&mut self, cx: &mut Context<Self>) {
        let Some((process, _)) = &mut self.exports.job else { return };
        let success = match process.poll() {
            Ok(None) => return,
            Ok(Some(status)) => status.success(),
            Err(_) => false,
        };
        let (_, work) = self.exports.job.take().expect("active job");
        let result = match work {
            Work::Export { name, path, started } => {
                // Godot may end well without the file, or leave the one of an earlier export.
                let fresh = fs::metadata(&path).and_then(|info| info.modified()).is_ok_and(|at| at + Duration::from_secs(2) >= started);
                if success && fresh {
                    let path = path.canonicalize().unwrap_or(path);
                    let status = format!("{name} exporté : {}{}", path.file_name().unwrap_or_default().to_string_lossy(), size(&path));
                    self.exports.exported = Some(path);
                    self.files.refresh();
                    Ok(status)
                } else {
                    Err(format!("L’export de {name} a échoué. Le détail est dans la Sortie."))
                }
            }
            Work::Install { from, folder, version } => {
                let done = if success { install(&from.0, &folder, &version) } else { Err("Ce fichier n’est pas un fichier de modèles d’export (.tpz).".into()) };
                done.map(|()| format!("Modèles d’export de Godot {version} installés."))
            }
        };
        self.output.stream.note(result.is_err(), result.clone().unwrap_or_else(|error| error));
        if result.is_err() {
            self.reveal_panel(Panel::Output, cx);
        }
        self.status = result.unwrap_or_else(|error| error);
        self.exports.listed = false;
    }

    /// The settings shown: the usual ones, all of them, or those a search finds.
    pub(crate) fn export_rows(&self) -> Vec<(usize, &NodeProperty)> {
        let search = self.export_search().to_lowercase();
        let words: Vec<&str> = search.split_whitespace().collect();
        let mut rows = Vec::new();
        for property in &self.exports.properties {
            let text = format!("{} {} {}", property.name, property.group, property.label).to_lowercase().replace(['_', '/'], " ");
            let shown = if words.is_empty() { self.exports.advanced || !property.advanced || property.revert.is_some() } else { words.iter().all(|word| text.contains(word)) };
            if shown {
                flatten(std::slice::from_ref(property), 0, &self.properties.expanded, &self.ramps, &mut rows);
            }
        }
        rows
    }

    /// The panel, in place of the 3D view like the settings of the project.
    pub(crate) fn show_export(&mut self, cx: &mut Context<Self>) {
        self.reveal_panel(Panel::Export, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_exported_file_as_godot_does() {
        let root = Path::new("/a/b/game");
        assert_eq!(from_project(root, Path::new("/a/b/game/build/x.exe")), "build/x.exe");
        assert_eq!(from_project(root, Path::new("/a/out/x.exe")), "../../out/x.exe");
        assert_eq!(from_project(root, Path::new("/Volumes/x.exe")), "/Volumes/x.exe");
    }

    #[test]
    fn installs_only_the_templates_of_this_godot() {
        let base = std::env::temp_dir().join(format!("workbench-templates-{}", std::process::id()));
        let unpacked = Unpacked(base.clone());
        let (from, to) = (base.join("from"), base.join("4.8.stable"));
        fs::create_dir_all(from.join("templates")).unwrap();
        assert!(install(&from, &to, "4.8.stable").is_err());
        fs::write(from.join("templates/version.txt"), "4.7.stable\n").unwrap();
        fs::write(from.join("templates/macos.zip"), "new").unwrap();
        assert!(install(&from, &to, "4.8.stable").unwrap_err().contains("4.7.stable"));
        assert!(!to.exists());
        fs::write(from.join("templates/version.txt"), "4.8.stable\n").unwrap();
        fs::create_dir_all(&to).unwrap();
        fs::write(to.join("macos.zip"), "old").unwrap();
        install(&from, &to, "4.8.stable").unwrap();
        assert_eq!(fs::read_to_string(to.join("macos.zip")).unwrap(), "new");
        drop(unpacked);
        assert!(!base.exists());
    }

    #[test]
    fn writes_every_file_or_none() {
        let base = std::env::temp_dir().join(format!("workbench-presets-{}", std::process::id()));
        let _gone = Unpacked(base.clone());
        fs::create_dir_all(&base).unwrap();
        let (a, b) = (base.join("a"), base.join("b"));
        fs::write(&b, "1").unwrap();
        let files = [
            Written { path: a.clone(), before: None, after: Some("x".into()) },
            Written { path: b.clone(), before: Some("1".into()), after: Some("2".into()) },
        ];
        write(&files, false).unwrap();
        assert_eq!((read(&a).unwrap().as_deref(), read(&b).unwrap().as_deref()), (Some("x"), Some("2")));
        fs::write(&b, "3").unwrap();
        assert!(write(&files, true).is_err());
        assert!(a.exists(), "nothing goes back when a file changed");
        fs::write(&b, "2").unwrap();
        write(&files, true).unwrap();
        assert_eq!((read(&a).unwrap(), read(&b).unwrap().as_deref()), (None, Some("1")));
    }
}
