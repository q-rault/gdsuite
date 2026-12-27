mod entries;
pub(crate) mod places;

use crate::file_actions::folder_target;
use crate::{Workbench, fit::Fit, layout::Panel, theme};
use crate::system::PathText as _;
use places::FilesMenu;
use gpui::{
    ClipboardItem, Context, Div, MouseButton, Pixels, Point, ScrollStrategy,
    UniformListScrollHandle, div, prelude::*, px, rgb,
};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Kind {
    Folder,
    Scene,
    File,
}

/// A scene of the project dragged from Fichiers, by its path from the project root.
pub struct SceneFileDrag(pub PathBuf);

/// Another file of the project dragged from Fichiers, such as a texture onto a property.
pub struct ProjectFileDrag(pub PathBuf);

impl ProjectFileDrag {
    pub fn resource_path(&self) -> String {
        format!("res://{}", self.0.slashed())
    }
}

struct Entry {
    /// From the folder shown: in the tree, from the project's.
    name: String,
    kind: Kind,
    /// Its place in the tree, and whether its files are shown.
    depth: usize,
    open: bool,
}

impl Entry {
    /// The name alone, without its folders.
    fn label(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or(&self.name)
    }
}

#[derive(serde::Deserialize)]
pub(super) struct InheritInfo {
    pub source: String,
    pub root: String,
    pub filename: String,
    pub uid: String,
    pub root_id: i64,
}

pub struct Files {
    inheritance: Option<InheritInfo>,
    root: PathBuf,
    pub(crate) directory: PathBuf,
    entries: Arc<Vec<Entry>>,
    pub(crate) sort: places::Sort,
    favorites: places::Favorites,
    /// The last click was on a favorite, not on the file itself.
    in_favorites: bool,
    places: places::Places,
    /// The menu open under a button of the panel.
    pub(crate) menu: places::MenuPlace,
    /// The Godot interface shows every folder in one tree, which starts at the
    /// project's, rather than one folder at a time.
    tree: bool,
    opened: std::collections::BTreeSet<PathBuf>,
    pub(crate) filter: String,
    /// The file clicked last, and the others chosen with it.
    pub(crate) selected: Option<String>,
    also: std::collections::BTreeSet<String>,
    /// Large pictures in a grid rather than a list.
    pub(crate) large: bool,
    /// The moves to undo and to redo, and whether ⌘Z is theirs.
    pub(crate) moves: crate::file_actions::Moves,
    pub(crate) deletion: Option<crate::file_actions::Deletion>,
    /// A new file, to open once its name is typed.
    pub(crate) created: Option<PathBuf>,
    /// The panel's place in the window.
    pub(crate) pane: gpui::Bounds<Pixels>,
    scroll: UniformListScrollHandle,
    /// Of the bars and the rows together, in a low panel.
    panel_scroll: gpui::ScrollHandle,
    error: Option<String>,
    verify_folder: Option<Point<Pixels>>,
    verify_scene: Option<Point<Pixels>>,
    pub(crate) verify_parent: Option<Point<Pixels>>,
    /// The scene the instances test drags into the 3D view.
    pub verify_instance: Option<Point<Pixels>>,
    pub verify_inherit_action: Option<Point<Pixels>>,
    /// Files the tests drag, by name.
    pub verify_files: std::collections::HashMap<String, Point<Pixels>>,
}

impl Files {
    pub fn open(scene: &Path, relative: &Path) -> Self {
        let root = scene
            .ancestors()
            .nth(relative.components().count())
            .expect("open.sh must provide an absolute document path")
            .to_path_buf();
        let mut files = Self {
            inheritance: None,
            root,
            directory: PathBuf::new(),
            entries: Arc::default(),
            sort: Default::default(),
            favorites: Default::default(),
            in_favorites: false,
            places: Default::default(),
            menu: None,
            tree: false,
            opened: Default::default(),
            filter: String::new(),
            selected: None,
            also: Default::default(),
            large: false,
            moves: Default::default(),
            deletion: None,
            created: None,
            pane: Default::default(),
            scroll: UniformListScrollHandle::new(),
            panel_scroll: gpui::ScrollHandle::new(),
            error: None,
            verify_folder: None,
            verify_scene: None,
            verify_parent: None,
            verify_instance: None,
            verify_inherit_action: None,
            verify_files: Default::default(),
        };
        files.show(PathBuf::new());
        files
    }

    /// The file of a path from the project root, kept inside the project.
    /// The project folder, where project.godot is.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn absolute(&self, relative: &Path) -> io::Result<PathBuf> {
        self.resolve(relative)
    }

    /// A file that does not exist yet, in an existing folder of the project.
    pub fn new_file(&self, relative: &Path) -> io::Result<PathBuf> {
        let name = relative.file_name().ok_or_else(|| io::Error::other("Nom de fichier manquant."))?;
        let folder = relative.parent().unwrap_or(Path::new(""));
        let folder = if folder.as_os_str().is_empty() { self.root.clone() } else { self.resolve(folder)? };
        let path = folder.join(name);
        if path.exists() {
            return Err(io::Error::other("Ce fichier existe déjà dans le projet."));
        }
        Ok(path)
    }

    /// Reads the shown folder again, after a file was written.
    pub fn refresh(&mut self) {
        if self.shows_tree() {
            self.read_tree();
        } else {
            self.show(self.directory.clone());
        }
    }

    pub(crate) fn shows_tree(&self) -> bool {
        self.tree && !self.large
    }

    /// Shows the project as a tree or folder by folder, and its files in rows or in a grid.
    pub(crate) fn set_view(&mut self, tree: bool, large: bool) {
        let before = self.shows_tree();
        let folder = self.target_folder();
        (self.tree, self.large) = (tree, large);
        if self.shows_tree() != before {
            self.filter.clear();
            self.show(folder);
        }
    }

    /// Where a new file goes: the folder shown, or in the tree the chosen one.
    pub(crate) fn target_folder(&self) -> PathBuf {
        let Some(chosen) = self.selected.as_ref().filter(|_| self.shows_tree()) else { return self.directory.clone() };
        let folder = self.entries.iter().any(|entry| entry.name == *chosen && entry.kind == Kind::Folder);
        let path = Path::new(chosen);
        if folder { path.to_path_buf() } else { path.parent().unwrap_or(Path::new("")).to_path_buf() }
    }

    /// What the panel calls this file of the project, when it is in the folder shown.
    pub(crate) fn name_of(&self, relative: &Path) -> Option<String> {
        let name = if self.shows_tree() { relative.as_os_str() } else { relative.file_name().filter(|_| relative.parent() == Some(&*self.directory))? };
        Some(name.to_string_lossy().into_owned())
    }

    /// Opens a folder of the tree, with those that hold it.
    pub(crate) fn unfold(&mut self, folder: &Path) {
        self.opened.remove(Path::new(""));
        self.opened.extend(folder.ancestors().filter(|folder| !folder.as_os_str().is_empty()).map(Path::to_path_buf));
    }

    /// The project's own folder is open unless it is in the list: it starts open.
    pub(crate) fn toggle_folder(&mut self, folder: &str) {
        if !self.opened.remove(Path::new(folder)) {
            self.opened.insert(folder.into());
        }
        self.read_tree();
    }

    /// The opened folders keep their place in the tree when they are moved.
    pub(crate) fn follow_folders(&mut self, moved: impl Fn(&Path) -> Option<PathBuf>) {
        self.opened = std::mem::take(&mut self.opened).into_iter().map(|folder| moved(&folder).unwrap_or(folder)).collect();
    }

    fn root_open(&self) -> bool {
        !self.filter.is_empty() || !self.opened.contains(Path::new(""))
    }

    pub(crate) fn filter_by(&mut self, text: &str) {
        if self.filter != text.trim() {
            self.filter = text.trim().to_owned();
            self.read_tree();
        }
    }

    /// Reads the open folders again. The chosen files that are still shown stay so.
    fn read_tree(&mut self) {
        if !self.shows_tree() {
            return;
        }
        self.read_favorites();
        let mut entries = Vec::new();
        self.error = match Self::read(&self.root, self.sort) {
            Ok(files) => {
                let files = if self.root_open() { files } else { Vec::new() };
                self.grow(files, Path::new(""), &self.filter.to_lowercase(), &mut entries);
                None
            }
            Err(error) => Some(format!("Impossible de lire le dossier du projet. {error}")),
        };
        self.entries = Arc::new(entries);
        let shown = |name: &String| self.entries.iter().any(|entry| entry.name == *name) || self.in_favorites && self.root.join(name).exists();
        self.also = std::mem::take(&mut self.also).into_iter().filter(shown).collect();
        let selected = self.selected.take().filter(shown);
        self.selected = selected.or_else(|| self.also.pop_last());
    }

    /// Adds these files to the tree, and those of the open folders. With a
    /// filter, those that hold it, in their folders.
    fn grow(&self, files: Vec<Entry>, folder: &Path, filter: &str, tree: &mut Vec<Entry>) {
        for file in files {
            let path = folder.join(&file.name);
            // Godot looks for each word of the filter.
            let name = file.name.to_lowercase();
            let named = filter.split_whitespace().all(|word| name.contains(word));
            let place = tree.len();
            let open = file.kind == Kind::Folder && (!filter.is_empty() || self.opened.contains(&path));
            let depth = path.components().count();
            tree.push(Entry { name: path.slashed(), kind: file.kind, depth, open });
            if open && let Ok(files) = Self::read(&self.root.join(&path), self.sort) {
                self.grow(files, &path, filter, tree);
            }
            if !named && tree.len() == place + 1 {
                tree.pop();
            }
        }
    }

    /// The text of a scene of the project, to instance it.
    pub fn read_scene(&self, relative: &Path) -> io::Result<String> {
        std::fs::read_to_string(self.resolve(relative)?)
    }

    /// Shows a folder of the project, as a click on it would.
    pub fn open_folder(&mut self, relative: &Path) {
        self.show(relative.to_path_buf());
    }

    fn resolve(&self, relative: &Path) -> io::Result<PathBuf> {
        let path = self.root.join(relative);
        if path.real()? != path || !path.starts_with(&self.root) {
            return Err(io::Error::other("Ce chemin sort du dossier du projet."));
        }
        Ok(path)
    }

    fn read(path: &Path, sort: places::Sort) -> io::Result<Vec<Entry>> {
        let mut entries = Vec::new();
        for entry in path.read_dir()? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') || name == "__workbench" {
                continue;
            }
            let file_type = entry.file_type()?;
            let kind = if file_type.is_dir() {
                Kind::Folder
            } else if file_type.is_file() {
                match Path::new(&name).extension().and_then(|ext| ext.to_str()) {
                    Some("tscn") => Kind::Scene,
                    Some("import" | "uid") => continue,
                    _ => Kind::File,
                }
            } else {
                continue;
            };
            entries.push(Entry { name, kind, depth: 0, open: false });
        }
        places::sort_entries(&mut entries, path, sort);
        Ok(entries)
    }

    pub(crate) fn show(&mut self, directory: PathBuf) {
        if self.shows_tree() {
            if let Err(error) = self.resolve(&directory) {
                self.error = Some(format!("Impossible de lire ce dossier. {error}"));
                return;
            }
            self.unfold(&directory);
            self.directory = PathBuf::new();
            self.choose(None);
            self.read_tree();
            if !directory.as_os_str().is_empty() {
                self.choose(self.name_of(&directory));
                if let Some(index) = self.entries.iter().position(|entry| Some(&entry.name) == self.selected.as_ref()) {
                    self.reveal(index);
                }
            }
            self.visited();
            return;
        }
        self.read_favorites();
        match self.resolve(&directory).and_then(|path| Self::read(&path, self.sort)) {
            Ok(entries) => {
                self.directory = directory;
                self.entries = Arc::new(entries);
                self.choose(None);
                self.error = None;
                self.scroll.scroll_to_item(0, ScrollStrategy::Top);
                self.visited();
            }
            Err(error) => self.error = Some(format!("Impossible de lire ce dossier. {error}")),
        }
    }

    pub(crate) fn resource_path(&self, name: &str) -> String {
        format!("res://{}", self.directory.join(name).slashed())
    }

    /// The names the folder shows.
    pub(crate) fn entry_names(&self) -> Vec<String> {
        self.entries.iter().map(|entry| entry.name.clone()).collect()
    }
}

impl Workbench {
    pub(super) fn files_panel(&self, cx: &mut Context<Self>) -> Div {
        let files = &self.files;
        let verify = self.verify.is_some();
        let selected_scene = files.selected.as_ref().is_some_and(|name| {
            Path::new(name).extension().and_then(|ext| ext.to_str()) == Some("tscn")
                && files.directory.join(name) != Path::new(&self.scene)
        });
        let path = format!("res://{}", files.directory.slashed());
        // A name to type or a question takes the place of the actions.
        let prompt = self.file_prompt(cx);
        let prompted = prompt.is_some();
        let geometry = cx.entity();
        let parent = files.directory.parent().map(Path::to_path_buf);
        let entity_target = cx.entity();
        // In a low panel, the toolbars scroll with the rows, which keep a few lines.
        if prompted {
            files.panel_scroll.scroll_to_bottom();
        }
        let rows = div()
            .id("files-panel")
            .track_scroll(&files.panel_scroll)
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .child(self.pane_header(Panel::Files, "", None, cx))
            .children(files.shows_tree().then(|| self.godot_file_tools(cx)))
            .children((!files.shows_tree()).then(|| {
                div()
                    .flex()
                    .items_center()
                    .flex_none()
                    .gap_1()
                    .px_1()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(theme::get().border))
                    .children(self.files_arrows(px(24.), cx))
                    .child(
                        theme::icon_action(crate::icons::PARENT_FOLDER, !files.directory.as_os_str().is_empty())
                            .id("files-parent")
                            .relative()
                            .children(self.point_of("files:parent".into(), cx))
                            // A file dropped here goes up one folder.
                            .when_some(parent, |button, parent| folder_target(button, parent, entity_target))
                            .children(verify.then(|| {
                                let entity = cx.entity();
                                hit_point(move |point, cx| {
                                    entity.update(cx, |this, _| {
                                        this.files.verify_parent = Some(point)
                                    });
                                })
                            }))
                            .tooltip(|_, cx| theme::tooltip(cx, "Dossier parent"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(parent) =
                                    this.files.directory.parent().map(Path::to_path_buf)
                                {
                                    this.files.show(parent);
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .id("files-path")
                            .min_w_0()
                            .flex_1()
                            .text_size(theme::text(11.))
                            .text_color(rgb(theme::get().muted))
                            .tooltip(theme::hint(path.clone()))
                            .child(Fit::new(path).or_cut()),
                    )
                    .child({
                        let large = files.large;
                        let icon = if large { crate::icons::FILE_LIST } else { crate::icons::FILE_PICTURES };
                        theme::icon_quiet(icon)
                            .id("files-large")
                            .relative()
                            .children(self.point_of("files:large".into(), cx))
                            .children(verify.then(|| {
                                let entity = cx.entity();
                                hit_point(move |point, cx| {
                                    entity.update(cx, |this, _| this.files.verify_files.insert("files:large".into(), point));
                                })
                            }))
                            .tooltip(move |_, cx| theme::tooltip(cx, if large { "Afficher en liste" } else { "Afficher de grandes vignettes" }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_large_files(!this.files.large);
                                cx.notify();
                            }))
                    })
                    .child(self.files_menu_button(FilesMenu::Favorites, theme::icon_quiet(crate::icons::FAVORITES), cx))
                    .child(self.files_menu_button(FilesMenu::Sort, theme::icon_quiet(crate::icons::SORT), cx))
            }))
            .children(files.error.as_ref().map(|message| {
                div()
                    .px_2()
                    .py_1()
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().warning))
                    .child(message.clone())
            }))
            .children((files.entries.is_empty() && !files.shows_tree()).then(|| {
                div()
                    .px_2()
                    .py_2()
                    .text_size(theme::text(12.))
                    .text_color(rgb(theme::get().muted))
                    .child("Dossier vide")
            }))
            .child(self.file_entries(cx))
            .children(self.number_input.as_ref().filter(|input| input.target == crate::inspector::InputTarget::InheritedSceneName).map(|input| {
                div().flex_none().px_2().py_1().text_size(theme::text(12.))
                    .child("Nom de la scène héritée")
                    .child(div().bg(rgb(theme::get().border)).px_1()
                        .child(format!("{}{}", input.text, if input.select_all { "" } else { "▏" })))
            }))
            .children(prompt)
            .children(files.selected.as_ref().filter(|_| !prompted && files.chosen().len() > 1).map(|_| {
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .border_t_1()
                    .border_color(rgb(theme::get().border))
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().muted))
                    .child(format!("{} éléments choisis", files.chosen().len()))
            }))
            .children(files.selected.as_ref().filter(|_| !prompted && files.chosen().len() == 1).map(|name| {
                let resource = files.resource_path(name);
                div()
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .px_1()
                    .border_t_1()
                    .border_color(rgb(theme::get().border))
                    .child(
                        theme::quiet("Copier le chemin")
                            .text_size(theme::text(11.))
                            .relative()
                            .children(self.point_of("files:copy-path".into(), cx))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        resource.clone(),
                                    ));
                                    this.status = format!("Chemin copié · {resource}");
                                    cx.notify();
                                }),
                            ),
                    )
                    .children(selected_scene.then(|| {
                        theme::control("Ouvrir", false)
                            .text_size(theme::text(11.))
                            .relative()
                            .children(self.point_of("files:open".into(), cx))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.open_scene_tab();
                                    cx.notify();
                                }),
                            )
                    }))
                    .children(Path::new(name).extension().is_some_and(|ext| ext == "tscn").then(|| {
                        let source = files.resource_path(name);
                        theme::quiet("Nouvelle scène héritée")
                            .text_size(theme::text(11.))
                            .relative()
                            .children(self.point_of("files:inherit".into(), cx))
                            .children(self.modes.inherited.then(|| {
                                let entity = cx.entity();
                                hit_point(move |point, cx| {
                                    entity.update(cx, |this, _| this.files.verify_inherit_action = Some(point));
                                })
                            }))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                                window.focus(&this.focus, cx);
                                if let Err(error) = this.send_command(&format!("inherit_info {}", serde_json::json!({"path": source}))) {
                                    this.status = error.to_string();
                                }
                                cx.notify();
                            }))
                    }))
                    .children(selected_scene.then(|| {
                        theme::quiet("Nouvelle fenêtre")
                            .text_size(theme::text(11.))
                            .relative()
                            .children(self.point_of("files:new-window".into(), cx))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.open_file_scene(window, cx);
                                    cx.notify();
                                }),
                            )
                    }))
            }));
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(theme::surface(true)))
            .children(self.point_of("files:pane".into(), cx))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.files_clicked()))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                this.open_files_menu(None, event.position);
                cx.notify();
            }))
            .child(
                gpui::canvas(move |bounds, _, cx| geometry.update(cx, |this, _| this.files.pane = bounds), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(rows)
            .children(self.context_menu_view(Panel::Files, files.pane, cx))
            .children(self.files_popup(cx))
    }

    pub(super) fn inherit_scene_name(&mut self, info: InheritInfo) {
        self.rename_input = None;
        self.number_input = Some(crate::inspector::NumberInput {
            target: crate::inspector::InputTarget::InheritedSceneName,
            text: info.filename.clone(),
            select_all: true,
        });
        self.files.inheritance = Some(info);
        self.status = "Entrée pour créer la scène · Échap pour annuler".into();
    }

    pub(super) fn create_inherited_scene(&mut self, name: &str) -> Result<(), String> {
        if self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        let info = self.files.inheritance.as_ref().ok_or("Choisissez une scène de base.")?;
        let name = name.trim();
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':', '"']) {
            return Err("Entrez un nom de fichier valide.".into());
        }
        let base = Path::new(info.source.strip_prefix("res://").ok_or("Chemin de scène invalide.")?);
        let name = if name.ends_with(".tscn") { name.to_owned() } else { format!("{name}.tscn") };
        let relative = base.with_file_name(name);
        let destination = self.files.new_file(&relative).map_err(|error| error.to_string())?;
        let source = self.files.read_scene(base).map_err(|error| error.to_string())?;
        let scene = crate::Instanced { resource: &info.source, text: &source }
            .inherited_scene(&info.root, &info.uid, info.root_id);
        let folder = destination.parent().ok_or("Dossier de scène introuvable.")?;
        let mut temporary = tempfile::NamedTempFile::new_in(folder).map_err(|error| error.to_string())?;
        std::io::Write::write_all(&mut temporary, scene.as_bytes()).map_err(|error| error.to_string())?;
        temporary.persist_noclobber(destination).map_err(|error| error.to_string())?;
        std::fs::write(self.preview.join(&relative), &scene).map_err(|error| error.to_string())?;
        let command = format!("register_scene_uid {}", serde_json::json!({
            "uid": info.uid, "path": format!("res://{}", relative.slashed())
        }));
        self.revival.register(&info.uid, &format!("res://{}", relative.slashed()));
        self.send_command(&command).map_err(|error| error.to_string())?;
        self.files.refresh();
        self.open_tab(&relative)?;
        self.files.inheritance = None;
        Ok(())
    }

    /// Opens the selected scene in a tab of this window.
    fn open_scene_tab(&mut self) {
        let Some(name) = &self.files.selected else {
            return;
        };
        let relative = self.files.directory.join(name);
        if let Err(error) = self.open_tab(&relative) {
            self.status = error;
        }
    }

    fn open_file_scene(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(name) = &self.files.selected else {
            return;
        };
        let relative = self.files.directory.join(name);
        if relative == Path::new(&self.scene)
            || relative.extension().and_then(|ext| ext.to_str()) != Some("tscn")
        {
            return;
        }
        if let Err(error) = self.files.resolve(&relative) {
            self.status = format!("Impossible d’ouvrir cette scène. {error}");
            return;
        }
        let arguments = vec![self.files.root.clone().into(), relative.clone().into()];
        self.open_window(arguments, relative.slashed(), window, cx);
    }

    /// Opens the window of projects, on its list or on a new project.
    pub(super) fn open_projects(&mut self, new: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let mut arguments = vec!["--start".into()];
        if new {
            arguments.push("new".into());
        }
        self.open_window(arguments, "les projets".into(), window, cx);
    }

    /// Another window, in a process of its own.
    fn open_window(&mut self, arguments: Vec<std::ffi::OsString>, what: String, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let child = crate::start::open_script().and_then(|mut script| script.args(arguments).spawn());
        match child {
            Ok(mut child) => {
                self.status = format!("Ouverture demandée · {what}");
                let task = cx.background_spawn(async move { child.wait() });
                cx.spawn_in(window, async move |entity, cx| {
                    let result = task.await;
                    let _ = cx.update(|_, cx| {
                        entity.update(cx, |this, cx| {
                            if !result.is_ok_and(|status| status.success()) {
                                this.status = format!("Impossible d’ouvrir {what}. Consultez le journal du lanceur.");
                                cx.notify();
                            }
                        })
                    });
                })
                .detach();
            }
            Err(error) => self.status = format!("Impossible d’ouvrir {what}. {error}"),
        }
    }
}

pub(crate) fn hit_point(read: impl Fn(Point<Pixels>, &mut gpui::App) + 'static) -> impl IntoElement {
    gpui::canvas(
        move |bounds, _, cx| read(bounds.center(), cx),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub(super) fn verify_project_files(
    entity: &gpui::WeakEntity<Workbench>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    use crate::{TestInput, run_test_input};
    scroll_to_test_file(entity, "stage", window, cx);
    let root_folder = entity
        .update(cx, |this, _| {
            this.files
                .verify_folder
                .expect("stage folder was not drawn")
        })
        .unwrap();
    run_test_input(TestInput::Click(root_folder), window, cx);
    window.draw(cx).clear(cx);
    scroll_to_test_file(entity, "stage.tscn", window, cx);
    let scene = entity
        .update(cx, |this, _| {
            assert_eq!(this.files.directory, Path::new("stage"));
            this.files
                .verify_scene
                .expect("active scene file was not drawn")
        })
        .unwrap();
    run_test_input(TestInput::Click(scene), window, cx);
    window.draw(cx).clear(cx);
    let parent = entity
        .update(cx, |this, _| {
            let name = this.files.selected.as_deref().unwrap();
            assert_eq!(this.files.resource_path(name), "res://stage/stage.tscn");
            assert!(this.document.dirty() && this.document.can_undo());
            this.files
                .verify_parent
                .expect("parent navigation was not drawn")
        })
        .unwrap();
    run_test_input(TestInput::Click(parent), window, cx);
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, _| {
            assert!(this.files.directory.as_os_str().is_empty());
            assert_eq!(this.selected_paths.as_slice(), ["ExtraFloor1"]);
        })
        .unwrap();
    println!("PROJECT FILES PASS folder, scene path and parent navigation");
}

/// A file as the list names it: the tree of Godot's interface has its whole path.
pub(crate) fn test_entry(entity: &gpui::WeakEntity<Workbench>, name: &str, cx: &mut gpui::App) -> String {
    let inside = format!("/{name}");
    entity.update(cx, |this, _| this.files.entry_names().into_iter().find(|entry| entry.ends_with(&inside))).unwrap().unwrap_or_else(|| name.to_owned())
}

pub(crate) fn scroll_to_test_file(
    entity: &gpui::WeakEntity<Workbench>,
    name: &str,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    entity
        .update(cx, |this, _| {
            let index = this
                .files
                .entries
                .iter()
                .position(|entry| entry.name == name)
                .unwrap();
            this.files.reveal(index);
        })
        .unwrap();
    window.draw(cx).clear(cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    #[cfg(unix)]
    #[test]
    fn browses_project_files_and_rejects_symlink_navigation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().real().unwrap();
        fs::write(root.join("project.godot"), "").unwrap();
        fs::write(root.join("start.tscn"), "").unwrap();
        fs::write(root.join("start.tscn.uid"), "").unwrap();
        fs::create_dir(root.join(".godot")).unwrap();
        fs::create_dir(root.join("scenes")).unwrap();
        fs::write(root.join("scenes/room.tscn"), "").unwrap();
        symlink("/tmp", root.join("outside")).unwrap();
        let mut files = Files::open(&root.join("start.tscn"), Path::new("start.tscn"));
        assert_eq!(
            files
                .entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["scenes", "project.godot", "start.tscn"]
        );
        files.show("scenes".into());
        assert_eq!(files.resource_path("room.tscn"), "res://scenes/room.tscn");
        assert_eq!(files.entries[0].name, "room.tscn");
        files.show("outside".into());
        assert!(files.error.is_some());
        assert_eq!(files.directory, Path::new("scenes"));
    }

    #[test]
    fn shows_the_project_as_a_tree() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().real().unwrap();
        fs::create_dir_all(root.join("scenes/rooms")).unwrap();
        for file in ["project.godot", "start.tscn", "scenes/door.gd", "scenes/rooms/hall.tscn"] {
            fs::write(root.join(file), "").unwrap();
        }
        let mut files = Files::open(&root.join("start.tscn"), Path::new("start.tscn"));
        files.set_view(true, false);
        assert_eq!(files.entry_names(), ["scenes", "project.godot", "start.tscn"]);
        assert_eq!(files.target_folder(), Path::new(""));
        files.toggle_folder("scenes");
        assert_eq!(files.entry_names(), ["scenes", "scenes/rooms", "scenes/door.gd", "project.godot", "start.tscn"]);
        assert_eq!(files.entries.iter().map(|entry| entry.depth).collect::<Vec<_>>(), [1, 2, 2, 1, 1]);
        assert_eq!((files.entries[2].label(), files.resource_path("scenes/door.gd").as_str()), ("door.gd", "res://scenes/door.gd"));
        // A new file goes beside the chosen one, or in the chosen folder.
        files.choose(Some("scenes/door.gd".into()));
        assert_eq!(files.target_folder(), Path::new("scenes"));
        files.choose(Some("scenes/rooms".into()));
        assert_eq!(files.target_folder(), Path::new("scenes/rooms"));
        // The filter looks in closed folders, and leaves them closed.
        files.filter_by("hall");
        assert_eq!(files.entry_names(), ["scenes", "scenes/rooms", "scenes/rooms/hall.tscn"]);
        assert_eq!(files.selected.as_deref(), Some("scenes/rooms"));
        files.filter_by("nothing");
        assert_eq!((files.entry_names().len(), files.selected.as_deref()), (0, None));
        files.filter_by("");
        assert_eq!(files.entry_names().len(), 5);
        // To show a folder is to open it and to choose it.
        files.show("scenes/rooms".into());
        assert_eq!((files.entry_names().len(), files.selected.as_deref()), (6, Some("scenes/rooms")));
        // Pictures show one folder: the chosen one.
        files.set_view(true, true);
        assert_eq!((files.directory.as_path(), files.entry_names()), (Path::new("scenes/rooms"), vec!["hall.tscn".to_owned()]));
        files.set_view(false, false);
        assert_eq!(files.directory, Path::new("scenes/rooms"));
    }
}
