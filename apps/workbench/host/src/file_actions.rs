//! What Fichiers changes on disk: new files, names, places and the trash.
//! Every change is made in the project and in the preview's copy of it, then
//! the open scenes and the open script follow.

use crate::files::{ProjectFileDrag, SceneFileDrag};
use crate::inspector::{InputTarget, NumberInput};
use crate::projects::Root;
use crate::relocate::{self, Move, valid_name};
use crate::{Document, ReloadAction, Workbench, script, theme};
use gpui::{Context, Div, MouseButton, Stateful, div, prelude::*, rgb};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum NewFile {
    Folder,
    Scene(Root),
    Script,
    Shader,
    ShaderInclude,
}

/// What the name typed in Fichiers is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FileName {
    New(NewFile),
    Rename,
}

impl NewFile {
    fn title(self) -> &'static str {
        match self {
            Self::Folder => "Nom du dossier",
            Self::Scene(_) => "Nom de la scène",
            Self::Script => "Nom du script",
            Self::Shader | Self::ShaderInclude => "Nom du shader",
        }
    }

    fn proposal(self) -> &'static str {
        match self {
            Self::Folder => "nouveau_dossier",
            Self::Scene(_) => "scene.tscn",
            Self::Script => "script.gd",
            Self::Shader => "shader.gdshader",
            Self::ShaderInclude => "shader.gdshaderinc",
        }
    }

    fn extension(self) -> Option<&'static str> {
        Path::new(self.proposal()).extension().and_then(|extension| extension.to_str())
    }
}

/// A folder of the project dragged from Fichiers.
pub(crate) struct FolderDrag(pub PathBuf);

/// Files and folders that wait for a confirmation, with the files that name them.
pub(crate) struct Deletion {
    paths: Vec<(PathBuf, bool)>,
    pub(crate) users: Vec<PathBuf>,
}

/// The moves of files that ⌘Z takes back while Fichiers has the last click.
#[derive(Default)]
pub(crate) struct Moves {
    past: Vec<Vec<Move>>,
    future: Vec<Vec<Move>>,
    /// The scene shown and its edits at the last click in Fichiers: once the
    /// scene changes, ⌘Z is its own again.
    clicked: Option<(String, (usize, usize))>,
}

impl Moves {
    pub(crate) fn leave(&mut self) {
        self.clicked = None;
    }
}

/// The names of a few files, and how many more there are.
fn named(files: &[PathBuf]) -> String {
    let names: Vec<_> = files.iter().take(3).map(|file| file.display().to_string()).collect();
    format!("{}{}", names.join(", "), if files.len() > 3 { "…" } else { "" })
}

/// The name with its extension. Another extension would change what the file is.
fn with_extension(name: &str, extension: Option<&str>) -> Result<String, String> {
    let name = valid_name(name)?;
    let Some(extension) = extension else { return Ok(name.to_owned()) };
    match name.rsplit_once('.') {
        Some((stem, typed)) if typed == extension && !stem.is_empty() => Ok(name.to_owned()),
        Some(_) => Err(format!("Le nom doit finir par .{extension}.")),
        None => Ok(format!("{name}.{extension}")),
    }
}

impl Workbench {
    pub(crate) fn selected_file(&self) -> Option<PathBuf> {
        let selected = self.files.selected.as_ref()?;
        let path = self.files.directory.join(selected);
        (path != Path::new("project.godot")).then_some(path)
    }

    /// Every file chosen, except Godot's own.
    pub(crate) fn chosen_files(&self) -> Vec<PathBuf> {
        self.files.chosen().into_iter().filter(|path| path != Path::new("project.godot")).collect()
    }

    pub(crate) fn name_file(&mut self, name: FileName) {
        let text = match name {
            FileName::New(new) => new.proposal().to_owned(),
            FileName::Rename => match self.selected_file().and_then(|path| Some(path.file_name()?.to_str()?.to_owned())) {
                Some(name) => name,
                None => return,
            },
        };
        self.rename_input = None;
        self.files.deletion = None;
        self.number_input = Some(NumberInput { target: InputTarget::FileName(name), text, select_all: true });
        self.status = "Entrée pour valider · Échap pour annuler".into();
    }

    pub(crate) fn name_new_file(&mut self, new: NewFile, cx: &mut Context<Self>) {
        self.reveal_panel(crate::layout::Panel::Files, cx);
        self.name_file(FileName::New(new));
    }

    pub(crate) fn finish_file_name(&mut self, name: FileName, text: &str) -> Result<(), String> {
        match name {
            FileName::New(new) => self.create_file(new, text),
            FileName::Rename => {
                let from = self.selected_file().ok_or("Choisissez un fichier.")?;
                let folder = self.files.root().join(&from).is_dir();
                let extension = from.extension().and_then(|extension| extension.to_str()).filter(|_| !folder);
                let to = from.with_file_name(with_extension(text, extension)?);
                self.move_files(vec![(from, to)])
            }
        }
    }

    pub(crate) fn create_file(&mut self, new: NewFile, name: &str) -> Result<(), String> {
        self.check_idle()?;
        let relative = self.files.target_folder().join(with_extension(name, new.extension())?);
        let file = self.files.new_file(&relative).map_err(|error| error.to_string())?;
        let text = match new {
            NewFile::Folder => None,
            NewFile::Scene(root) => Some(root.scene(&crate::project::autoload_name(&relative.to_string_lossy()))),
            NewFile::Script => Some(script::template("Node")),
            NewFile::Shader => Some(script::shader_template("spatial")),
            // Godot creates it empty.
            NewFile::ShaderInclude => Some(String::new()),
        };
        // Godot's preview runs a copy of the project, which needs the file too.
        let copy = self.preview.join(&relative);
        let write = |path: &Path| match &text {
            Some(text) => std::fs::write(path, text),
            None => std::fs::create_dir(path),
        };
        write(&file).and_then(|()| write(&copy)).map_err(|error| format!("Impossible de créer {}. {error}", relative.display()))?;
        self.files.unfold(relative.parent().unwrap_or(Path::new("")));
        self.files.refresh();
        self.files.choose(self.files.name_of(&relative));
        self.reopen_script_project();
        self.status = format!("{} créé.", relative.display());
        if new != NewFile::Folder {
            self.files.created = Some(relative);
        }
        Ok(())
    }

    /// Opens the file that a name typed in Fichiers has just created.
    pub(crate) fn open_created_file(&mut self, cx: &mut Context<Self>) {
        let Some(relative) = self.files.created.take() else { return };
        if relative.extension().is_some_and(|extension| extension == "tscn") {
            if let Err(error) = self.open_tab(&relative) {
                self.status = error;
            }
        } else {
            let path = self.files.root().join(relative);
            self.open_script(&path, cx);
        }
    }

    fn check_idle(&self) -> Result<(), String> {
        if self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() || self.project.waiting() || self.imports.importing() || self.exports.working() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        Ok(())
    }

    /// Links are written in the files: edits not saved yet would lose them.
    fn check_files_free(&self) -> Result<(), String> {
        self.check_idle()?;
        if self.any_dirty() {
            return Err("Enregistrez d’abord les scènes et les scripts modifiés : leurs liens vers les fichiers vont changer.".into());
        }
        Ok(())
    }

    /// Drops a file or folder of the project in another folder, with those
    /// chosen with it.
    pub(crate) fn drop_in_folder(&mut self, from: &Path, folder: &Path) {
        let mut moves = Vec::new();
        for from in self.files.dragged(from) {
            let Some(name) = from.file_name() else { continue };
            if from.parent() != Some(folder) && from != folder {
                moves.push((from.clone(), folder.join(name)));
            }
        }
        if let Err(error) = self.move_files(moves) {
            self.status = error;
        }
    }

    pub(crate) fn move_files(&mut self, moves: Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
        let moves: Vec<_> = moves.into_iter().filter(|(from, to)| from != to).collect();
        if moves.is_empty() {
            return Ok(());
        }
        let mut changes = Vec::new();
        for (from, to) in moves {
            if from == Path::new("project.godot") {
                return Err("project.godot marque le dossier du projet : il reste à sa place.".into());
            }
            let folder = self.files.absolute(&from).map_err(|error| format!("Impossible de déplacer {}. {error}", from.display()))?.is_dir();
            changes.push(Move { from, to, folder });
        }
        self.apply_moves(&changes)?;
        self.files.moves.past.push(changes);
        self.files.moves.future.clear();
        self.files_clicked();
        Ok(())
    }

    fn apply_moves(&mut self, changes: &[Move]) -> Result<(), String> {
        self.check_files_free()?;
        let what = |change: &Move| match changes.len() {
            1 => change.from.display().to_string(),
            count => format!("{count} éléments"),
        };
        let first = changes.first().ok_or("Choisissez un fichier.")?;
        let failed = |error: std::io::Error| format!("Impossible de déplacer {}. {error}", what(first));
        for change in changes {
            self.files.absolute(&change.from).map_err(failed)?;
            let parent = change.to.parent().unwrap_or(Path::new(""));
            if !parent.as_os_str().is_empty() {
                self.files.absolute(parent).map_err(failed)?;
            }
        }
        let linked = relocate::relocate(self.files.root(), changes).map_err(failed)?;
        let copied = relocate::relocate(&self.preview, changes);
        let to = match changes {
            [change] => change.to.display().to_string(),
            _ => format!("res://{}", first.to.parent().unwrap_or(Path::new("")).display()),
        };
        let status = match linked.len() {
            0 => format!("{} → {to}", what(first)),
            1 => format!("{} → {to} · 1 fichier mis à jour", what(first)),
            count => format!("{} → {to} · {count} fichiers mis à jour", what(first)),
        };
        self.status = status.clone();
        let reload = self.follow_moves(changes, &linked);
        if let Err(error) = copied {
            // A file added since Workbench opened: its preview comes at the next launch.
            self.status = format!("{status}. L’aperçu ne suit pas : rouvrez le projet. {error}");
            return Ok(());
        }
        for change in changes {
            let ids: Vec<_> = relocate::ids(self.files.root(), &change.to)
                .into_iter()
                .map(|(uid, file)| {
                    let path = format!("res://{}", file.display());
                    self.revival.register(&uid, &path);
                    serde_json::json!({ "uid": uid, "path": path })
                })
                .collect();
            let sent = self.send_command(&format!("moved_files {}", serde_json::json!({ "ids": ids, "from": change.from, "to": change.to })));
            sent.map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        }
        let scripts = changes.iter().any(|change| change.folder || change.to.extension().is_some_and(|extension| extension == "gd"));
        if let Some(classes) = scripts.then(|| crate::classes::refresh(&self.preview, &self.classes.known)).flatten() {
            // The scene comes back with the preview, whose classes have their new paths.
            self.restart_for_classes(&classes, Some(status));
        } else if reload {
            let paths = self.selected_paths.to_vec();
            self.stage_reload(self.document.text(), &paths, None, &self.document.files())
                .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Files { status }))?;
        }
        Ok(())
    }

    /// The last click was in Fichiers: ⌘Z takes back the last move.
    pub(crate) fn files_clicked(&mut self) {
        self.files.moves.clicked = Some((self.scene.clone(), self.document.history_place()));
    }

    /// Something else was done since: ⌘Z is no longer for a move.
    pub(crate) fn files_left(&mut self) {
        self.files.moves.clicked = None;
    }

    pub(crate) fn files_active(&self, redo: bool) -> bool {
        let moves = &self.files.moves;
        let waiting = if redo { &moves.future } else { &moves.past };
        !waiting.is_empty()
            && self.panel_shown(crate::layout::Panel::Files)
            && moves.clicked.as_ref().is_some_and(|(scene, place)| *scene == self.scene && *place == self.document.history_place())
    }

    /// Takes the last move back, or makes it again.
    pub(crate) fn files_history(&mut self, redo: bool) {
        let moves = &mut self.files.moves;
        let Some(changes) = (if redo { moves.future.pop() } else { moves.past.pop() }) else { return };
        let made = if redo {
            changes.clone()
        } else {
            changes.iter().map(|change| Move { from: change.to.clone(), to: change.from.clone(), folder: change.folder }).collect()
        };
        match self.apply_moves(&made) {
            Ok(()) => {
                let moves = &mut self.files.moves;
                if redo { moves.past.push(changes) } else { moves.future.push(changes) }
                self.status = format!("{} : {}", if redo { "Déplacement rétabli" } else { "Déplacement annulé" }, self.status);
                self.files_clicked();
            }
            Err(error) => {
                // The same undo works once the reason is gone.
                let moves = &mut self.files.moves;
                if redo { moves.future.push(changes) } else { moves.past.push(changes) }
                self.status = error;
            }
        }
    }

    pub(crate) fn show_large_files(&mut self, large: bool) {
        self.files.set_view(self.layout.interface().tree(), large);
        if let Err(error) = self.layout.set_large_files(large) {
            self.status = format!("Ce choix n’a pas pu être gardé. {error}");
        }
    }

    /// The tabs, the script and the panels take the new paths. Whether the
    /// scene shown changed. A scene that did loses its undo: it names old paths.
    fn follow_moves(&mut self, changes: &[Move], linked: &[PathBuf]) -> bool {
        let root = self.files.root().to_path_buf();
        let follow = |scene: &mut String, document: &mut Document| {
            let target = relocate::target(changes, Path::new(&*scene));
            let changed = target.is_some() || linked.contains(&PathBuf::from(&*scene)) || changes.iter().any(|change| document.mentions(change, linked));
            if let Some(target) = target {
                *scene = target.to_string_lossy().into_owned();
            }
            if changed && let Ok(moved) = Document::open(root.join(&*scene)) {
                *document = moved;
            }
            changed
        };
        let reload = follow(&mut self.scene, &mut self.document);
        for tab in self.tabs.entries.iter_mut().flatten() {
            follow(&mut tab.scene, &mut tab.document);
        }
        self.debugger_files_moved(changes);
        self.follow_script_move(changes, linked);
        self.reopen_script_project();
        self.project.forget();
        self.exports.forget();
        self.imports.follow(|file| relocate::target(changes, file));
        self.previews.refresh();
        self.properties.path = None;
        self.request_properties();
        self.remember_tabs();
        let directory = relocate::target(changes, &self.files.directory).unwrap_or_else(|| self.files.directory.clone());
        if let Err(error) = self.files.follow_favorites(changes) {
            self.status = format!("Les favoris n’ont pas suivi. {error}");
        }
        self.files.follow_folders(|folder| relocate::target(changes, folder));
        for change in changes {
            self.files.unfold(change.to.parent().unwrap_or(Path::new("")));
        }
        self.files.show(directory);
        for change in changes {
            self.files.also_choose(self.files.name_of(&change.to));
        }
        reload
    }

    /// Asks before the trash, and names the files that would lose these.
    pub(crate) fn ask_deletion(&mut self) -> Result<(), String> {
        let chosen = self.chosen_files();
        if chosen.is_empty() {
            return Err("Choisissez un fichier.".into());
        }
        self.check_files_free()?;
        self.number_input = None;
        let paths = chosen
            .into_iter()
            .map(|path| Ok((path.clone(), self.files.absolute(&path).map_err(|error| error.to_string())?.is_dir())))
            .collect::<Result<Vec<_>, String>>()?;
        let users = relocate::users(self.files.root(), &paths);
        let open: Vec<PathBuf> = (0..self.tabs.entries.len()).map(|index| PathBuf::from(self.tab_scene(index))).collect();
        if let Some(scene) = open.iter().find(|scene| paths.iter().any(|(path, _)| scene.starts_with(path))) {
            return Err(format!("{} est ouverte : fermez son onglet d’abord.", scene.display()));
        }
        // Godot could not show the scene again without the file.
        if let Some(scene) = open.iter().find(|scene| users.contains(scene)) {
            let what = match paths.as_slice() {
                [(path, _)] => path.display().to_string(),
                _ => "un de ces fichiers".to_owned(),
            };
            return Err(format!("La scène ouverte {} utilise {what} : retirez-le de la scène d’abord.", scene.display()));
        }
        self.files.deletion = Some(Deletion { paths, users });
        self.status.clear();
        Ok(())
    }

    pub(crate) fn confirm_deletion(&mut self) {
        let Some(deletion) = self.files.deletion.take() else { return };
        if let Err(error) = self.check_files_free() {
            self.status = error;
            return;
        }
        let mut gone = Vec::new();
        let mut failed = None;
        for (path, _) in deletion.paths {
            if let Err(error) = relocate::trash(self.files.root(), &path) {
                failed = Some(format!("Impossible de mettre {} à la corbeille. {error}", path.display()));
                break;
            }
            let _ = relocate::remove(&self.preview, &path);
            let disk = self.files.root().join(&path);
            self.drop_scripts(|open| open.path.starts_with(&disk));
            self.imports.forget(&path);
            gone.push(path);
        }
        if !gone.is_empty() {
            self.reopen_script_project();
            self.project.forget();
            self.exports.forget();
        }
        self.files.refresh();
        self.status = match (failed, gone.as_slice()) {
            (Some(error), _) => error,
            (None, [path]) => format!("{} est dans la corbeille.", path.display()),
            (None, gone) => format!("{} éléments sont dans la corbeille.", gone.len()),
        };
    }

    /// The menu of a file, or of the folder shown.
    pub(crate) fn open_files_menu(&mut self, name: Option<String>, position: gpui::Point<gpui::Pixels>) {
        // As in Godot, a right click on a chosen file keeps the others.
        if !name.as_ref().is_some_and(|name| self.files.is_chosen(name)) {
            self.files.choose(name);
        }
        self.files.deletion = None;
        self.context_menu = Some(crate::context_menu::ContextMenu {
            position,
            entries: crate::context_menu::FILES,
            panel: crate::layout::Panel::Files,
        });
    }

    fn file_button(&self, name: &'static str, button: Div, cx: &mut Context<Self>, action: impl Fn(&mut Self) + 'static) -> Div {
        let entity = cx.entity();
        button
            .relative()
            .text_size(theme::text(11.))
            .children(self.verify.is_some().then(|| {
                crate::workspaces::hit_box(move |hitbox, cx| {
                    entity.update(cx, |this, _| {
                        let point = this.test.mark(name.into(), hitbox);
                        this.files.verify_files.insert(name.into(), point);
                    });
                })
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                action(this);
                cx.notify();
            }))
    }

    /// The name being typed, or the deletion to confirm, under the files.
    pub(crate) fn file_prompt(&self, cx: &mut Context<Self>) -> Option<Div> {
        let bar = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_1()
            .px_2()
            .py_1()
            .border_t_1()
            .border_color(rgb(theme::get().border))
            .text_size(theme::text(12.));
        if let Some(input) = &self.number_input
            && let InputTarget::FileName(name) = input.target
        {
            let title = match name {
                FileName::New(new) => new.title(),
                FileName::Rename => "Nouveau nom",
            };
            let roots = matches!(name, FileName::New(NewFile::Scene(_))).then(|| {
                div().flex().flex_wrap().gap_1().children([
                    (Root::Space, "root:3D"),
                    (Root::Plane, "root:2D"),
                    (Root::Interface, "root:interface"),
                ].map(|(root, point)| {
                    let button = theme::control(root.label(), name == FileName::New(NewFile::Scene(root))).h(theme::tall(22.));
                    self.file_button(point, button, cx, move |this| {
                        if let Some(input) = &mut this.number_input {
                            input.target = InputTarget::FileName(FileName::New(NewFile::Scene(root)));
                        }
                    })
                }))
            });
            return Some(
                bar.child(title)
                    .child(
                        div()
                            .bg(rgb(if input.select_all { theme::get().selected } else { theme::get().field }))
                            .px_1()
                            .child(format!("{}{}", input.text, if input.select_all { "" } else { "▏" })),
                    )
                    .children(roots),
            );
        }
        let deletion = self.files.deletion.as_ref()?;
        let (what, one) = match deletion.paths.as_slice() {
            [(path, folder)] => (format!("{}{}", if *folder { "le dossier " } else { "" }, path.display()), true),
            paths => (format!("{} éléments", paths.len()), false),
        };
        let used = match (deletion.users.as_slice(), one) {
            ([], true) => "Aucun fichier du projet ne le nomme.".to_owned(),
            ([], false) => "Aucun autre fichier du projet ne les nomme.".to_owned(),
            ([user], true) => format!("{} l’utilise et perdra son lien.", user.display()),
            ([user], false) => format!("{} en utilise et perdra ses liens.", user.display()),
            (users, true) => format!("{} fichiers l’utilisent et perdront leur lien : {}", users.len(), named(users)),
            (users, false) => format!("{} fichiers en utilisent et perdront leurs liens : {}", users.len(), named(users)),
        };
        Some(
            bar.child(format!("Mettre {what} à la corbeille ?"))
                .child(div().text_color(rgb(if deletion.users.is_empty() { theme::get().muted } else { theme::get().warning })).child(used))
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(self.file_button("delete:yes", theme::control("Mettre à la corbeille", false), cx, Self::confirm_deletion))
                        .child(self.file_button("delete:no", theme::quiet("Annuler"), cx, |this| this.files.deletion = None)),
                ),
        )
    }
}

/// Lets files and folders drop on an element that stands for a folder.
pub(crate) fn folder_target(element: Stateful<Div>, folder: PathBuf, entity: gpui::Entity<Workbench>) -> Stateful<Div> {
    let drop = move |from: PathBuf| {
        let (folder, entity) = (folder.clone(), entity.clone());
        move |cx: &mut gpui::App| {
            entity.update(cx, |this, cx| {
                this.drop_in_folder(&from, &folder);
                cx.notify();
            });
        }
    };
    let (scene, file, other) = (drop.clone(), drop.clone(), drop);
    let highlight = |style: gpui::StyleRefinement| style.bg(rgb(theme::get().accent)).text_color(rgb(theme::get().accent_ink));
    element
        .drag_over::<SceneFileDrag>(move |style, _, _, _| highlight(style))
        .drag_over::<ProjectFileDrag>(move |style, _, _, _| highlight(style))
        .drag_over::<FolderDrag>(move |style, _, _, _| highlight(style))
        .on_drop(move |drag: &SceneFileDrag, _, cx| scene(drag.0.clone())(cx))
        .on_drop(move |drag: &ProjectFileDrag, _, cx| file(drag.0.clone())(cx))
        .on_drop(move |drag: &FolderDrag, _, cx| other(drag.0.clone())(cx))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_the_extension() {
        assert_eq!(with_extension("mur", Some("webp")).unwrap(), "mur.webp");
        assert_eq!(with_extension("mur.webp", Some("webp")).unwrap(), "mur.webp");
        assert!(with_extension("mur.png", Some("webp")).is_err());
        assert_eq!(with_extension("dossier", None).unwrap(), "dossier");
        assert!(with_extension(".gd", Some("gd")).is_err());
    }
}
