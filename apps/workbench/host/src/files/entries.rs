//! What Fichiers shows of a folder: its files in rows, or as large pictures
//! in a grid, as Godot's FileSystem dock does, and the files chosen in it.

use super::places::{FilesMenu, favorite_target};
use super::{Entry, Files, Kind, ProjectFileDrag, SceneFileDrag, hit_point};
use crate::file_actions::{FolderDrag, folder_target};
use crate::godot::{self, RowMargin, branches};
use crate::{Workbench, fit::Fit, theme};
use gpui::{App, ClickEvent, Context, Entity, Image, MouseButton, Stateful, Window, div, img, prelude::*, px, rgb, uniform_list};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The rows keep this height, however low the panel is.
const LEAST: f32 = 46.;
/// The side of a large picture, and the space a file takes in the grid.
const PICTURE: f32 = 64.;
const TILE: f32 = 92.;
const TILE_HEIGHT: f32 = 106.;
/// What the row over the favorites answers to: no file has a slash first.
const FAVORITES: &str = "/favorites";
/// The folders of the Godot interface.
const FOLDER: u32 = 0x7da8e1;
const FOLDER_ON_LIGHT: u32 = 0x3b6fb5;

impl Files {
    /// Whether a file is among those chosen.
    pub(crate) fn is_chosen(&self, name: &str) -> bool {
        self.selected.as_deref() == Some(name) || self.selected.is_some() && self.also.contains(name)
    }

    /// The chosen files, by their path from the project, in the order shown.
    pub(crate) fn chosen(&self) -> Vec<PathBuf> {
        if self.in_favorites {
            // Its folder may be closed in the tree.
            return self.selected.iter().map(PathBuf::from).collect();
        }
        self.entries.iter().filter(|entry| self.is_chosen(&entry.name)).map(|entry| self.directory.join(&entry.name)).collect()
    }

    /// The files a drag of this one takes: all those chosen, when it is one of them.
    pub(crate) fn dragged(&self, path: &Path) -> Vec<PathBuf> {
        let chosen = self.chosen();
        if chosen.iter().any(|file| file == path) { chosen } else { vec![path.to_path_buf()] }
    }

    /// Chooses one file only.
    pub(crate) fn choose(&mut self, name: Option<String>) {
        self.selected = name;
        self.also.clear();
        self.deletion = None;
        self.in_favorites = false;
    }

    /// Chooses one more file.
    pub(crate) fn also_choose(&mut self, name: Option<String>) {
        if let Some(name) = name.filter(|name| !self.is_chosen(name)) {
            self.also.extend(self.selected.replace(name));
        }
    }

    /// Adds a file to those chosen, or takes it away: ⌘-click.
    fn toggle(&mut self, name: &str) {
        self.deletion = None;
        self.in_favorites = false;
        if !self.is_chosen(name) {
            self.also.extend(self.selected.replace(name.to_owned()));
        } else if self.selected.as_deref() == Some(name) {
            self.selected = self.also.pop_last();
        } else {
            self.also.remove(name);
        }
    }

    /// Chooses the files between the last one clicked and this one: ⇧-click.
    fn extend_to(&mut self, name: &str) {
        self.deletion = None;
        self.in_favorites = false;
        let place = |name: &str| self.entries.iter().position(|entry| entry.name == name);
        let (Some(from), Some(to)) = (self.selected.as_deref().and_then(place), place(name)) else {
            return self.choose(Some(name.to_owned()));
        };
        // The first one stays where the next range starts.
        self.also = self.entries[from.min(to)..=from.max(to)].iter().map(|entry| entry.name.clone()).collect();
    }

    /// The files in a row of the grid, for the width of the panel.
    fn columns(&self) -> usize {
        ((f32::from(self.pane.size.width) / TILE) as usize).max(1)
    }

    /// Scrolls to a file, in the list or in the grid.
    pub(super) fn reveal(&self, index: usize) {
        // The favorites and the project's own folder are over the tree.
        let row = match self.large {
            true => index / self.columns(),
            false if self.shows_tree() => index + self.favorite_rows() + 1,
            false => index,
        };
        self.scroll.scroll_to_item(row, gpui::ScrollStrategy::Nearest);
        // The rows come after the two bars, and what may be said over them.
        let over = 2 + usize::from(self.error.is_some()) + usize::from(self.entries.is_empty() && !self.shows_tree());
        self.panel_scroll.scroll_to_item(over);
    }
}

/// What the rows need of the panel, kept for the time of a frame.
struct Shown {
    entries: Arc<Vec<Entry>>,
    chosen: Vec<bool>,
    favorites: Vec<(String, bool)>,
    pictures: HashMap<String, Arc<Image>>,
    directory: PathBuf,
    active: String,
    verify: bool,
    entity: Entity<Workbench>,
}

impl Workbench {
    pub(super) fn file_entries(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let files = &self.files;
        let entries = files.entries.clone();
        let marked = files.favorites();
        let pictures = entries
            .iter()
            .map(|entry| &entry.name)
            .chain(marked.iter().filter(|_| files.shows_tree()).map(|(name, _)| name))
            .filter_map(|name| {
                let key = crate::previews::file_key(&files.resource_path(name));
                self.previews.picture(&key).map(|picture| (name.clone(), picture))
            })
            .collect();
        let shown = Shown {
            chosen: entries.iter().map(|entry| !files.in_favorites && files.is_chosen(&entry.name)).collect(),
            favorites: if files.shows_tree() && !files.favorites.folded { files.favorites() } else { Vec::new() },
            pictures,
            directory: files.directory.clone(),
            active: self.scene.clone(),
            verify: self.verify.is_some(),
            entity: cx.entity(),
            entries,
        };
        if files.shows_tree() {
            return self.file_tree(shown, cx).into_any_element();
        }
        let count = shown.entries.len();
        let columns = if files.large { files.columns() } else { 1 };
        let large = files.large;
        uniform_list("project-files", count.div_ceil(columns), move |range, _, _| {
            range
                .map(|row| {
                    if !large {
                        return shown.row(row);
                    }
                    let tiles = row * columns..((row + 1) * columns).min(count);
                    div().id(("files-row", row)).flex().h(px(TILE_HEIGHT)).px_1().children(tiles.map(|index| shown.tile(index)))
                })
                .collect()
        })
        .track_scroll(&files.scroll)
        .flex_1()
        .min_h(px(LEAST))
        .w_full()
        .into_any_element()
    }

    /// The project's folders and files in one tree, as Godot shows them.
    fn file_tree(&self, shown: Shown, cx: &mut Context<Self>) -> gpui::UniformList {
        // The favorites, then the project's folder.
        let root = shown.favorites.len() + 1;
        let depths: Vec<_> = std::iter::once(0)
            .chain(shown.favorites.iter().map(|_| 1))
            .chain(std::iter::once(0))
            .chain(shown.entries.iter().map(|entry| entry.depth))
            .collect();
        let selected = match &self.files.selected {
            Some(name) if self.files.in_favorites => shown.favorites.iter().position(|(path, _)| path == name).map(|index| index + 1),
            Some(name) => shown.entries.iter().position(|entry| entry.name == *name).map(|index| index + root + 1),
            None => Some(root),
        };
        let filtered = !self.files.filter.is_empty();
        let margins: Vec<_> = branches(&depths, selected)
            .into_iter()
            .enumerate()
            .map(|(row, branch)| RowMargin {
                depth: depths[row],
                branch,
                arrow: match row.checked_sub(root + 1).map(|index| &shown.entries[index]) {
                    Some(entry) => (entry.kind == Kind::Folder && !filtered).then_some(entry.open),
                    None if row == 0 => Some(!self.files.favorites.folded),
                    None => (row == root && !filtered).then(|| self.files.root_open()),
                },
                entity: cx.entity(),
                kind: self.verify.is_some().then_some("file"),
                toggle: |this, folder| match folder {
                    FAVORITES => this.files.favorites.folded ^= true,
                    folder => this.files.toggle_folder(folder),
                },
            })
            .collect();
        uniform_list("project-files", depths.len(), move |range, _, _| {
            range
                .map(|row| match row {
                    0 => shown.favorites_row(&margins[0]),
                    row if row < root => shown.favorite(row - 1, selected == Some(row), &margins[row]),
                    row if row == root => shown.root(selected == Some(root), &margins[row]),
                    row => shown.branch(row - root - 1, &margins[row]),
                })
                .collect()
        })
        .track_scroll(&self.files.scroll)
        .flex_1()
        .min_h(px(LEAST))
        .w_full()
        .mt(px(10.))
    }

    /// The path of what is chosen, the filter, and the choice of the view.
    pub(super) fn godot_file_tools(&self, cx: &mut Context<Self>) -> gpui::Div {
        let palette = theme::get();
        let files = &self.files;
        let path = format!("res://{}", files.selected.as_deref().unwrap_or_default());
        let line = || div().flex().items_center().gap_1();
        let button = |icon: &'static str| theme::icon_action(icon, true).size(theme::tall(28.)).rounded(px(4.));
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_1()
            .p_1()
            .child(
                line()
                    .children(self.files_arrows(px(24.), cx))
                    .child(
                        div().id("files-path").flex_1().min_w_0().h(theme::tall(28.)).flex().items_center().rounded(px(4.)).bg(rgb(palette.field)).tooltip(theme::hint(path.clone()))
                            // The empty sides give their place before the icon does.
                            .child(div().w(px(8.)).min_w_0())
                            .child(div().flex_1().min_w(px(16.)).child(Fit::new(path).or_cut_then_icon(theme::icon("Folder", palette.muted), px(16.))))
                            .child(div().w(px(8.)).min_w_0()),
                    )
                    .child(
                        button(crate::icons::FILE_PICTURES)
                            .id("files-large")
                            .relative()
                            .children(self.point_of("files:large".into(), cx))
                            .children(self.verify.is_some().then(|| {
                                let entity = cx.entity();
                                hit_point(move |point, cx| {
                                    entity.update(cx, |this, _| this.files.verify_files.insert("files:large".into(), point));
                                })
                            }))
                            .tooltip(theme::hint("Afficher de grandes vignettes, dossier par dossier"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_large_files(true);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                line().child(self.filter_field(crate::inspector::InputTarget::FileFilter, &files.filter, "Filtrer les fichiers", cx)).child(
                    self.files_menu_button(FilesMenu::Sort, button(crate::icons::SORT), cx),
                ),
            )
    }

    pub(super) fn click_file(&mut self, name: &str, kind: Kind, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let modifiers = event.modifiers();
        if crate::keys::command(modifiers) {
            return self.files.toggle(name);
        }
        if modifiers.shift {
            return self.files.extend_to(name);
        }
        self.files.choose(Some(name.to_owned()));
        if self.files.shows_tree() {
            self.files.visited();
        }
        let double = event.click_count() == 2;
        if kind == Kind::Folder && self.files.shows_tree() {
            if double {
                self.files.toggle_folder(name);
            }
        } else if kind == Kind::Folder {
            self.files.show(self.files.directory.join(name));
        } else if kind == Kind::Scene && double {
            self.open_scene_tab();
        } else if double && name.ends_with(".tres") && self.open_bus_layout(&self.files.directory.join(name)).is_ok() {
            self.reveal_panel(crate::layout::Panel::Audio, cx);
        } else if double && kind == Kind::File && crate::script::is_text(Path::new(name)) && !(theme::godot() && name.ends_with(".tres")) {
            match self.files.absolute(&self.files.directory.join(name)) {
                Ok(path) => self.open_script(&path, cx),
                Err(error) => self.status = format!("Impossible d’ouvrir le script. {error}"),
            }
        }
    }
}

impl Shown {
    /// The project's folder, over the tree.
    fn root(&self, chosen: bool, margin: &RowMargin) -> Stateful<gpui::Div> {
        let row = self.tree_row("files-root".into(), 0, chosen, theme::icon("Folder", FOLDER), "res://".into(), godot::row_text(chosen));
        let (left, right) = (self.entity.clone(), self.entity.clone());
        folder_target(row, PathBuf::new(), self.entity.clone())
            .children(self.verify.then(|| godot::mark_point(&self.entity, "files:root".into())))
            .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                cx.stop_propagation();
                right.update(cx, |this, cx| {
                    this.open_files_menu(None, event.position);
                    cx.notify();
                });
            })
            .on_click(move |_, window, cx| {
                left.update(cx, |this, cx| {
                    window.focus(&this.focus, cx);
                    this.files.choose(None);
                    this.files.visited();
                    cx.notify();
                });
            })
            .children(margin.draw(usize::MAX, ""))
    }

    /// The list of the favorites, over the project's folder. A file dropped there is added.
    fn favorites_row(&self, margin: &RowMargin) -> Stateful<gpui::Div> {
        let row = self.tree_row("files-marked".into(), 0, false, div().children(crate::icons::path(crate::icons::FAVORITES).map(|path| crate::icons::picture(&path, 16.))), "Favoris :".into(), godot::row_text(false));
        let entity = self.entity.clone();
        favorite_target(row, self.entity.clone())
            .children(self.verify.then(|| {
                hit_point(move |point, cx| {
                    entity.update(cx, |this, _| this.files.verify_files.insert(FAVORITES.into(), point));
                })
            }))
            .children(margin.draw(usize::MAX - 1, FAVORITES))
    }

    fn favorite(&self, index: usize, chosen: bool, margin: &RowMargin) -> Stateful<gpui::Div> {
        let (name, folder) = self.favorites[index].clone();
        let kind = if folder { Kind::Folder } else { Kind::File };
        let entry = Entry { name: name.clone(), kind, depth: 1, open: false };
        let color = if self.current(&entry) { rgb(theme::get().accent_text) } else { godot::row_text(chosen) };
        let row = self.tree_row(("files-favorite", index).into(), 1, chosen, self.picture(&entry, 16., 16.), entry.label().to_owned(), color);
        let (left, right, verify, path) = (self.entity.clone(), self.entity.clone(), self.entity.clone(), name.clone());
        let (menu, point_name) = (name.clone(), format!("{FAVORITES}:{name}"));
        row.cursor_pointer()
            .tooltip(theme::hint(format!("res://{name}")))
            .children(self.verify.then(|| godot::mark_point(&self.entity, format!("files:favorite:{name}"))))
            .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                cx.stop_propagation();
                right.update(cx, |this, cx| {
                    this.open_files_menu(Some(menu.clone()), event.position);
                    this.files.in_favorites = true;
                    cx.notify();
                });
            })
            .on_click(move |event, window, cx| {
                left.update(cx, |this, cx| {
                    this.click_favorite(&path, folder, event, window, cx);
                    cx.notify();
                });
            })
            .children(self.verify.then(|| {
                hit_point(move |point, cx| {
                    verify.update(cx, |this, _| this.files.verify_files.insert(point_name.clone(), point));
                })
            }))
            .children(margin.draw(usize::MAX / 2 + index, &name))
    }

    /// A file of the tree, at the depth of its folders.
    fn branch(&self, index: usize, margin: &RowMargin) -> Stateful<gpui::Div> {
        let entry = &self.entries[index];
        let chosen = self.chosen[index];
        let color = if self.current(entry) { rgb(theme::get().accent_text) } else { godot::row_text(chosen) };
        let row = self.tree_row(index.into(), entry.depth, chosen, self.picture(entry, 16., 16.), entry.label().to_owned(), color);
        self.answer(row, index).children(margin.draw(index, &entry.name))
    }

    fn tree_row(&self, id: gpui::ElementId, depth: usize, chosen: bool, picture: impl IntoElement, label: String, color: gpui::Rgba) -> Stateful<gpui::Div> {
        let left = 22. + 12. * depth as f32;
        div()
            .id(id)
            .relative()
            .w_full()
            .h(theme::tall(godot::ROW))
            .child(
                div()
                    .absolute()
                    .left(px(left - 4.))
                    .right(px(14.))
                    .top_0()
                    .h_full()
                    .rounded(px(3.))
                    .when(chosen, |row| row.bg(rgb(crate::theme::get().row)))
                    .when(!chosen, |row| row.hover(|style| style.bg(rgb(crate::theme::get().over_panel(crate::godot::HOVER))))),
            )
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .right(px(18.))
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(color)
                    .child(div().size(px(16.)).flex_none().child(picture))
                    .child(div().min_w_0().truncate().child(label)),
            )
    }

    /// A file in the list: its small picture and its name.
    fn row(&self, index: usize) -> Stateful<gpui::Div> {
        let entry = &self.entries[index];
        let row = div()
            .id(index)
            .relative()
            .h(theme::tall(25.))
            .w_full()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .text_size(theme::text(12.))
            .child(div().size(theme::tall(18.)).flex_none().flex().items_center().justify_center().child(self.picture(entry, 18., 16.)))
            .child(div().min_w_0().flex_1().truncate().child(entry.name.clone()))
            .children(self.current(entry).then(|| theme::dot(theme::get().accent)));
        self.answer(row, index)
    }

    /// A file in the grid: a large picture over its name.
    fn tile(&self, index: usize) -> Stateful<gpui::Div> {
        let entry = &self.entries[index];
        let tile = div()
            .id(index)
            .relative()
            .w(px(TILE - 4.))
            .m(px(2.))
            .h(px(TILE_HEIGHT - 4.))
            .flex_none()
            .p_1()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .rounded(crate::theme::small())
            .text_size(theme::text(11.))
            .child(div().size(px(PICTURE)).flex_none().flex().items_center().justify_center().child(self.picture(entry, PICTURE, 40.)))
            .child(
                div()
                    .w_full()
                    .h(theme::tall(28.))
                    .flex()
                    .justify_center()
                    .gap_1()
                    .children(self.current(entry).then(|| theme::dot(theme::get().accent)))
                    .child(div().min_w_0().truncate().child(entry.name.clone())),
            );
        self.answer(tile, index)
    }

    fn current(&self, entry: &Entry) -> bool {
        self.directory.join(&entry.name) == Path::new(&self.active)
    }

    /// Godot's picture of the file, or the icon of its kind.
    fn picture(&self, entry: &Entry, picture: f32, icon: f32) -> gpui::AnyElement {
        if let Some(found) = self.pictures.get(&entry.name) {
            return img(found.clone()).size(px(picture)).object_fit(gpui::ObjectFit::Contain).rounded(crate::theme::small()).into_any_element();
        }
        let folder = entry.kind == Kind::Folder;
        let name = crate::icons::file(&entry.name, folder);
        if folder && icon < 20. {
            // Godot tints its folder icons; the other icons keep their colors.
            return theme::icon(name, if !theme::dark() { FOLDER_ON_LIGHT } else if theme::godot() { FOLDER } else { theme::get().accent_text }).into_any_element();
        }
        match crate::icons::path(name) {
            Some(path) if folder => {
                gpui::svg().external_path(path).size(px(icon)).text_color(rgb(theme::get().accent_text)).into_any_element()
            }
            Some(path) => crate::icons::picture(&path, icon).into_any_element(),
            None => div().into_any_element(),
        }
    }

    /// Makes an element answer to clicks and drags as its file.
    fn answer(&self, element: Stateful<gpui::Div>, index: usize) -> Stateful<gpui::Div> {
        let entry = &self.entries[index];
        let (name, kind, entity) = (entry.name.clone(), entry.kind, self.entity.clone());
        let relative = self.directory.join(&name);
        let chosen = self.chosen[index];
        let count = self.chosen.iter().filter(|chosen| **chosen).count();
        let label = if chosen && count > 1 { format!("{count} éléments") } else { entry.label().to_owned() };
        let label = move |_: gpui::Point<gpui::Pixels>, _: &mut Window, cx: &mut App| cx.new(|_| crate::workspaces::DragLabel(label.clone().into()));
        // The tree colors its rows itself, after their lines.
        let element = element.cursor_pointer().when(entry.depth == 0, |element| {
            element
                .when(chosen, |row| row.bg(rgb(theme::get().selected)))
                .hover(move |row| row.bg(rgb(if chosen { theme::get().selected } else { theme::get().hover })))
        });
        let element = match kind {
            // Scene drops are validated by the destination.
            Kind::Scene => element.on_drag(SceneFileDrag(relative), move |_, at, window, cx| label(at, window, cx)),
            // Any other file drags onto a resource property of the inspector.
            Kind::File => element.on_drag(ProjectFileDrag(relative), move |_, at, window, cx| label(at, window, cx)),
            Kind::Folder => folder_target(element, relative.clone(), entity.clone())
                .on_drag(FolderDrag(relative), move |_, at, window, cx| label(at, window, cx)),
        };
        element
            .on_mouse_down(MouseButton::Right, {
                let (entity, name) = (entity.clone(), name.clone());
                move |event, _, cx| {
                    cx.stop_propagation();
                    entity.update(cx, |this, cx| {
                        this.open_files_menu(Some(name.clone()), event.position);
                        cx.notify();
                    });
                }
            })
            .children(self.verify.then(|| self.test_point(entry)))
            .on_click(move |event, window, cx| {
                entity.update(cx, |this, cx| {
                    this.click_file(&name, kind, event, window, cx);
                    cx.notify();
                });
            })
    }

    /// Where the tests find the file.
    fn test_point(&self, entry: &Entry) -> impl IntoElement + use<> {
        let (entity, name, kind) = (self.entity.clone(), entry.name.clone(), entry.kind);
        let folder = self.directory.as_os_str().is_empty() && name == "stage";
        let scene = self.current(entry);
        crate::workspaces::hit_box(move |hitbox, cx| {
            entity.update(cx, |this, _| {
                let point = this.test.mark(format!("file:{name}"), hitbox);
                let files = &mut this.files;
                files.verify_files.insert(name.clone(), point);
                if folder {
                    files.verify_folder = Some(point);
                } else if scene {
                    files.verify_scene = Some(point);
                }
                if kind == Kind::Scene && matches!(name.as_str(), "coin.tscn" | "coin/coin.tscn") {
                    files.verify_instance = Some(point);
                }
            });
        })
    }
}
