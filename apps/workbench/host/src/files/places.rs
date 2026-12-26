//! How Fichiers finds files again: the favorites, that Godot's own editor
//! shares, the order of the files, and the places seen before.

use super::{Entry, Files, Kind};
use crate::files::{ProjectFileDrag, SceneFileDrag};
use crate::file_actions::FolderDrag;
use crate::popup;
use crate::relocate::{self, Move};
use crate::{Workbench, theme};
use gpui::{ClickEvent, Context, Div, Pixels, Point, Stateful, Window, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// How many places Godot keeps.
const PLACES: usize = 20;

/// The order of the files of a folder, as Godot's menu lists them.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Name,
    NameReverse,
    Type,
    TypeReverse,
    Newest,
    Oldest,
}

impl Sort {
    const ALL: [(Self, &'static str); 6] = [
        (Self::Name, "Trier par nom (croissant)"),
        (Self::NameReverse, "Trier par nom (décroissant)"),
        (Self::Type, "Trier par type (croissant)"),
        (Self::TypeReverse, "Trier par type (décroissant)"),
        (Self::Newest, "Trier par dernière modification"),
        (Self::Oldest, "Trier par première modification"),
    ];
}

/// Godot's order of names: without the case, `_` first, and `2` before `10`.
pub(super) fn natural(a: &str, b: &str) -> Ordering {
    let special = |name: &str| !name.starts_with(['.', '_']);
    let (first, second) = (a.to_lowercase(), b.to_lowercase());
    let (mut left, mut right) = (first.as_str(), second.as_str());
    let digits = |text: &str| text.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(text.len());
    let order = loop {
        let (Some(x), Some(y)) = (left.chars().next(), right.chars().next()) else { break left.len().cmp(&right.len()) };
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let (one, two);
            (one, left) = left.split_at(digits(left));
            (two, right) = right.split_at(digits(right));
            let (one, two) = (one.trim_start_matches('0'), two.trim_start_matches('0'));
            let order = one.len().cmp(&two.len()).then_with(|| one.cmp(two));
            if order.is_ne() {
                break order;
            }
        } else if x != y {
            break x.cmp(&y);
        } else {
            (left, right) = (&left[x.len_utf8()..], &right[y.len_utf8()..]);
        }
    };
    special(a).cmp(&special(b)).then(order).then_with(|| a.cmp(b))
}

/// The folders, then the files in the order chosen. Only the names turn the folders around.
pub(super) fn sort_entries(entries: &mut [Entry], folder: &Path, sort: Sort) {
    let split = |name: &str| {
        let path = Path::new(name);
        let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
        format!("{}{}", part(path.extension()), part(path.file_stem()))
    };
    entries.sort_by(|a, b| {
        let names = natural(&a.name, &b.name);
        if a.kind == Kind::Folder && b.kind == Kind::Folder {
            return if sort == Sort::NameReverse { names.reverse() } else { names };
        }
        (a.kind != Kind::Folder).cmp(&(b.kind != Kind::Folder)).then_with(|| match sort {
            Sort::Name => names,
            Sort::NameReverse => names.reverse(),
            Sort::Type => natural(&split(&a.name), &split(&b.name)),
            Sort::TypeReverse => natural(&split(&b.name), &split(&a.name)),
            Sort::Newest | Sort::Oldest => names,
        })
    });
    if matches!(sort, Sort::Newest | Sort::Oldest) {
        // Read once per file, and only for this order.
        entries.sort_by_cached_key(|entry| {
            let folder_entry = entry.kind == Kind::Folder;
            let time = if folder_entry { None } else { folder.join(&entry.name).metadata().and_then(|data| data.modified()).ok() };
            let age = time.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |time| time.as_nanos() as i128);
            (!folder_entry, if sort == Sort::Newest { -age } else { age })
        });
    }
}

/// The files the user marked, as Godot writes them: `res://` paths, one per
/// line, where a folder ends with `/`.
#[derive(Default)]
pub(crate) struct Favorites {
    lines: Vec<String>,
    pub(super) folded: bool,
}

/// The places seen in Fichiers, and which one is shown.
#[derive(Default)]
pub(crate) struct Places {
    seen: Vec<String>,
    at: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum FilesMenu {
    Sort,
    Favorites,
}

#[derive(Clone)]
pub(crate) enum FilesChoice {
    Sort(Sort),
    Refresh,
    Favorite(String),
}

impl Files {
    /// Where Godot 4.8 keeps the favorites of a project.
    fn favorites_file(&self) -> PathBuf {
        self.root.join(".godot/editor/favorites")
    }

    pub(super) fn read_favorites(&mut self) {
        let text = std::fs::read_to_string(self.favorites_file()).unwrap_or_default();
        self.favorites.lines = text.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect();
    }

    /// The favorites that still exist, by their path from the project.
    pub(super) fn favorites(&self) -> Vec<(String, bool)> {
        let known = |line: &String| {
            let path = line.strip_prefix("res://").filter(|path| !path.is_empty())?;
            let (path, folder) = path.strip_suffix('/').map_or((path, false), |path| (path, true));
            let kind = self.root.join(path).metadata().ok()?;
            (kind.is_dir() == folder).then(|| (path.to_owned(), folder))
        };
        self.favorites.lines.iter().filter_map(known).collect()
    }

    pub(crate) fn is_favorite(&self, path: &Path) -> bool {
        let path = format!("res://{}", path.display());
        self.favorites.lines.iter().any(|line| line.trim_end_matches('/') == path)
    }

    /// Marks files, or takes their mark away. What another editor marked in the meantime stays.
    pub(crate) fn mark(&mut self, paths: &[PathBuf], favorite: bool) -> std::io::Result<()> {
        self.read_favorites();
        for path in paths {
            let line = format!("res://{}{}", path.display(), if self.root.join(path).is_dir() { "/" } else { "" });
            self.favorites.lines.retain(|known| favorite || *known != line);
            if favorite && !self.favorites.lines.contains(&line) {
                self.favorites.lines.push(line);
            }
        }
        self.write_favorites()
    }

    fn write_favorites(&self) -> std::io::Result<()> {
        let file = self.favorites_file();
        std::fs::create_dir_all(file.parent().expect("inside the project"))?;
        std::fs::write(file, self.favorites.lines.iter().map(|line| format!("{line}\n")).collect::<String>())
    }

    /// The favorites keep their files when these move.
    pub(crate) fn follow_favorites(&mut self, changes: &[Move]) -> std::io::Result<()> {
        self.read_favorites();
        let mut moved = false;
        for line in &mut self.favorites.lines {
            let Some(path) = line.strip_prefix("res://") else { continue };
            let (path, end) = path.strip_suffix('/').map_or((path, ""), |path| (path, "/"));
            if let Some(target) = relocate::target(changes, Path::new(path)) {
                *line = format!("res://{}{end}", target.display());
                moved = true;
            }
        }
        if moved { self.write_favorites() } else { Ok(()) }
    }

    /// The rows over the project's own folder in the tree.
    pub(super) fn favorite_rows(&self) -> usize {
        1 + if self.favorites.folded { 0 } else { self.favorites().len() }
    }

    fn place(&self) -> String {
        match &self.selected {
            Some(name) if self.shows_tree() => name.clone(),
            _ => self.directory.to_string_lossy().into_owned(),
        }
    }

    /// Keeps the place shown, unless it is already the last one.
    pub(super) fn visited(&mut self) {
        let place = self.place();
        let places = &mut self.places;
        if places.seen.get(places.at) == Some(&place) {
            return;
        }
        places.seen.truncate(places.at + 1);
        places.seen.push(place);
        if places.seen.len() > PLACES {
            places.seen.remove(0);
        }
        places.at = places.seen.len() - 1;
    }

    pub(crate) fn can_step(&self, forward: bool) -> bool {
        if forward { self.places.at + 1 < self.places.seen.len() } else { self.places.at > 0 }
    }

    /// Goes back to the place seen before, or forward again. One that is gone is passed over.
    pub(crate) fn step(&mut self, forward: bool) {
        while self.can_step(forward) {
            self.places.at = if forward { self.places.at + 1 } else { self.places.at - 1 };
            let place = self.places.seen[self.places.at].clone();
            if self.root.join(&place).exists() {
                // What this shows is not one more place.
                let places = std::mem::take(&mut self.places);
                self.go_to(Path::new(&place));
                self.places = places;
                return;
            }
            self.places.seen.remove(self.places.at);
            if forward {
                self.places.at -= 1;
            }
        }
    }

    /// Shows a file or a folder where it is, and chooses it.
    pub(crate) fn go_to(&mut self, path: &Path) {
        self.filter.clear();
        let folder = self.root.join(path).is_dir();
        let parent = path.parent().unwrap_or(Path::new(""));
        if self.shows_tree() {
            self.unfold(parent);
            self.choose((!path.as_os_str().is_empty()).then(|| path.to_string_lossy().into_owned()));
            self.read_tree();
        } else {
            self.show(if folder { path } else { parent }.to_path_buf());
            if !folder {
                self.choose(self.name_of(path));
            }
        }
        if let Some(index) = self.entries.iter().position(|entry| Some(&entry.name) == self.selected.as_ref()) {
            self.reveal(index);
        }
        self.visited();
    }
}

impl Workbench {
    pub(crate) fn mark_files(&mut self, paths: &[PathBuf], favorite: bool) {
        self.status = match self.files.mark(paths, favorite) {
            Ok(()) if favorite => "Ajouté aux favoris, que l’éditeur Godot partage.".into(),
            Ok(()) => "Retiré des favoris.".into(),
            Err(error) => format!("Les favoris n’ont pas pu être enregistrés. {error}"),
        };
    }

    fn choose_in_files(&mut self, choice: FilesChoice, window: &mut Window, cx: &mut Context<Self>) {
        self.files.menu = None;
        match choice {
            FilesChoice::Sort(sort) => {
                self.files.sort = sort;
                self.files.refresh();
                if let Err(error) = self.layout.set_file_sort(sort) {
                    self.status = format!("Ce choix n’a pas pu être gardé. {error}");
                }
            }
            FilesChoice::Refresh => self.files.refresh(),
            FilesChoice::Favorite(path) => {
                window.focus(&self.focus, cx);
                self.files.go_to(Path::new(&path));
            }
        }
    }

    /// The menu open over the files, if any.
    pub(super) fn files_popup(&self, cx: &mut Context<Self>) -> Option<gpui::Deferred> {
        let (menu, at) = self.files.menu?;
        let mut entries = match menu {
            FilesMenu::Sort => Sort::ALL.map(|(sort, label)| popup::Entry { checked: sort == self.files.sort, ..popup::Entry::new(label, FilesChoice::Sort(sort)) }).into(),
            FilesMenu::Favorites => self.files.favorites().into_iter().map(|(path, _)| popup::Entry::new(&path, FilesChoice::Favorite(path.clone()))).collect::<Vec<_>>(),
        };
        match menu {
            FilesMenu::Sort => entries.push(popup::Entry { line: true, ..popup::Entry::new("Relire les fichiers du projet", FilesChoice::Refresh) }),
            FilesMenu::Favorites if entries.is_empty() => entries.push(popup::Entry { label: "Aucun favori".into(), ..Default::default() }),
            FilesMenu::Favorites => {}
        }
        Some(self.popup("files", at, self.files.pane, entries, Self::choose_in_files, |menu| menu, cx))
    }

    pub(super) fn files_menu_button(&self, menu: FilesMenu, button: Div, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, words) = match menu {
            FilesMenu::Sort => ("files-sort", "Trier les fichiers"),
            FilesMenu::Favorites => ("files-favorites", "Favoris"),
        };
        button.id(id).relative().children(self.point_of(id.into(), cx)).tooltip(theme::hint(words)).on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            // Under the button, inside the panel.
            this.files.menu = Some((menu, event.position() + gpui::point(px(0.), px(14.))));
            cx.notify();
        }))
    }

    /// Godot's two arrows, before the path.
    pub(super) fn files_arrows(&self, size: Pixels, cx: &mut Context<Self>) -> [Stateful<Div>; 2] {
        [(false, crate::icons::BACK, "files-back", "Fichier ou dossier précédent"), (true, crate::icons::FORWARD, "files-forward", "Fichier ou dossier suivant")].map(|(forward, icon, id, words)| {
            theme::icon_action(icon, self.files.can_step(forward))
                .size(size)
                .rounded(px(4.))
                .id(id)
                .relative()
                .children(self.point_of(id.into(), cx))
                .tooltip(theme::hint(words))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.files.step(forward);
                    cx.notify();
                }))
        })
    }

    pub(super) fn click_favorite(&mut self, name: &str, folder: bool, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if folder && event.click_count() == 2 {
            window.focus(&self.focus, cx);
            self.files.unfold(Path::new(name));
            return self.files.go_to(Path::new(name));
        }
        let kind = match name.ends_with(".tscn") {
            _ if folder => Kind::Folder,
            true => Kind::Scene,
            false => Kind::File,
        };
        self.click_file(name, kind, event, window, cx);
        self.files.in_favorites = true;
    }
}

/// Files dropped on an element are marked.
pub(super) fn favorite_target(element: Stateful<Div>, entity: gpui::Entity<Workbench>) -> Stateful<Div> {
    let drop = move |path: &Path, cx: &mut gpui::App| {
        entity.update(cx, |this, cx| {
            let paths = this.files.dragged(path);
            this.mark_files(&paths, true);
            cx.notify();
        });
    };
    let (scene, file) = (drop.clone(), drop.clone());
    let over = |style: gpui::StyleRefinement| style.bg(rgb(theme::get().accent));
    element
        .drag_over::<SceneFileDrag>(move |style, _, _, _| over(style))
        .drag_over::<ProjectFileDrag>(move |style, _, _, _| over(style))
        .drag_over::<FolderDrag>(move |style, _, _, _| over(style))
        .on_drop(move |drag: &SceneFileDrag, _, cx| scene(&drag.0, cx))
        .on_drop(move |drag: &ProjectFileDrag, _, cx| file(&drag.0, cx))
        .on_drop(move |drag: &FolderDrag, _, cx| drop(&drag.0, cx))
}

/// The place of a menu, from the button that opened it.
pub(crate) type MenuPlace = Option<(FilesMenu, Point<Pixels>)>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, SystemTime};

    fn project(files: &[&str]) -> (tempfile::TempDir, Files) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        for file in files {
            fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            fs::write(root.join(file), "").unwrap();
        }
        let files = Files::open(&root.join("start.tscn"), Path::new("start.tscn"));
        (folder, files)
    }

    #[test]
    fn sorts_as_godot() {
        let (_folder, mut files) = project(&["b/x", "a/x", "start.tscn", "level10.gd", "Level2.gd", "_first.gd", "icon.png"]);
        let mut order = |sort| {
            files.sort = sort;
            files.refresh();
            files.entry_names()
        };
        assert_eq!(order(Sort::Name), ["a", "b", "_first.gd", "icon.png", "Level2.gd", "level10.gd", "start.tscn"]);
        assert_eq!(order(Sort::NameReverse), ["b", "a", "start.tscn", "level10.gd", "Level2.gd", "icon.png", "_first.gd"]);
        assert_eq!(order(Sort::Type), ["a", "b", "_first.gd", "Level2.gd", "level10.gd", "icon.png", "start.tscn"]);
        assert_eq!(order(Sort::TypeReverse), ["a", "b", "start.tscn", "icon.png", "level10.gd", "Level2.gd", "_first.gd"]);
        let root = files.root.clone();
        for (age, name) in ["icon.png", "start.tscn", "_first.gd", "Level2.gd", "level10.gd"].iter().enumerate() {
            fs::File::options().write(true).open(root.join(name)).unwrap().set_modified(SystemTime::now() - Duration::from_secs(60 * age as u64)).unwrap();
        }
        files.sort = Sort::Newest;
        files.refresh();
        assert_eq!(files.entry_names()[..4], ["a", "b", "icon.png", "start.tscn"]);
        files.sort = Sort::Oldest;
        files.refresh();
        assert_eq!(files.entry_names()[..4], ["a", "b", "level10.gd", "Level2.gd"]);
    }

    #[test]
    fn keeps_the_favorites_where_godot_does() {
        let (_folder, mut files) = project(&["start.tscn", "art/wall.png", "art/floor.png"]);
        let file = files.root.join(".godot/editor/favorites");
        files.mark(&["art".into(), "start.tscn".into()], true).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "res://art/\nres://start.tscn\n");
        // Godot marked another one since, and one that is gone.
        fs::write(&file, "res://art/\nres://start.tscn\nres://art/wall.png\nres://gone.png\n").unwrap();
        files.mark(&["start.tscn".into()], false).unwrap();
        assert_eq!(files.favorites(), [("art".to_owned(), true), ("art/wall.png".to_owned(), false)]);
        assert!(files.is_favorite(Path::new("art")) && !files.is_favorite(Path::new("start.tscn")));
        fs::rename(files.root.join("art"), files.root.join("images")).unwrap();
        files.follow_favorites(&[Move { from: "art".into(), to: "images".into(), folder: true }]).unwrap();
        assert_eq!(files.favorites(), [("images".to_owned(), true), ("images/wall.png".to_owned(), false)]);
    }

    #[test]
    fn goes_back_to_the_places_seen() {
        let (_folder, mut files) = project(&["start.tscn", "a/b/deep.gd", "c/other.gd"]);
        files.show("a".into());
        files.show("a/b".into());
        files.show("c".into());
        files.step(false);
        assert_eq!(files.directory, Path::new("a/b"));
        files.step(false);
        assert!(files.can_step(false) && files.can_step(true));
        fs::remove_dir_all(files.root.join("a/b")).unwrap();
        files.step(true);
        assert_eq!(files.directory, Path::new("c"), "a folder that is gone is passed over");
        files.step(false);
        files.show("".into());
        assert!(!files.can_step(true), "a new place drops those that followed");
        // In the tree, a place is a file.
        files.set_view(true, false);
        files.go_to(Path::new("a"));
        files.go_to(Path::new("c/other.gd"));
        assert_eq!(files.selected.as_deref(), Some("c/other.gd"));
        files.step(false);
        assert_eq!(files.selected.as_deref(), Some("a"));
        files.step(true);
        assert_eq!(files.selected.as_deref(), Some("c/other.gd"));
    }
}
