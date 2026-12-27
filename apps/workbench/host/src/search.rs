//! The command search, opened with F3 as in Blender, or ⌘⇧P. It replaces the
//! top bar while it is open: the 3D view is a native layer above the window's
//! own elements, so a floating box would hide under it. The quick opening of
//! a file by its name is the same bar.

use crate::commands::Command;
use crate::{TOOLBAR, Workbench, theme};
use std::path::Path;
use gpui::{Context, MouseButton, Window, div, prelude::*, px, rgb};

/// The most results shown at once.
const SHOWN: usize = 8;

#[derive(Default)]
pub struct CommandSearch {
    pub query: String,
    pub selected: usize,
    /// The files to choose from, or none for the commands.
    files: Option<Vec<String>>,
}

/// What a result starts or opens.
#[derive(Clone, Debug, PartialEq)]
enum Found {
    Command(Command),
    /// From the project folder.
    File(String),
}

/// What Godot opens or shows, by extension.
const SCENES: &[&str] = &["tscn"];
const SCRIPTS: &[&str] = &["gd"];
const FILES: &[&str] = &[
    "tscn", "gd", "gdshader", "gdshaderinc", "tres", "res", "scn", "png", "jpg", "jpeg", "webp", "svg", "exr", "hdr", "glb", "gltf", "blend", "fbx", "obj", "wav",
    "ogg", "mp3", "ttf", "otf", "woff2", "json", "csv", "cfg", "txt", "md",
];

impl CommandSearch {
    fn found(&self) -> Vec<Found> {
        match &self.files {
            None => matches(&self.query).into_iter().map(Found::Command).collect(),
            Some(files) => matching_files(&self.query, files).into_iter().map(|file| Found::File(file.to_owned())).collect(),
        }
    }
}

/// The files whose path contains every word of the query. A name that starts
/// with the first word goes first, then one that contains it, then a folder.
fn matching_files<'a>(query: &str, files: &'a [String]) -> Vec<&'a str> {
    let query = normalize(query.trim());
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(u8, usize, &str)> = files
        .iter()
        .filter_map(|file| {
            let path = normalize(file);
            if !words.iter().all(|word| path.contains(word)) {
                return None;
            }
            let name = path.rsplit('/').next().unwrap_or(&path);
            let rank = match words.first() {
                Some(word) if name.starts_with(word) => 0,
                Some(word) if name.contains(word) => 1,
                Some(_) => 2,
                None => 0,
            };
            Some((rank, path.len(), file.as_str()))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(.., file)| file).collect()
}

/// Lowercase, without accents, so that « renommer » finds « Renommer » and
/// « echelle » finds « Échelle ».
pub(crate) fn normalize(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'œ' => 'o',
            other => other,
        })
        .collect()
}

/// The commands that contain every word of the query, in their label or
/// their menu name. Labels that start with the query come first, then
/// labels with a word that starts with it, then the menu order.
pub fn matches(query: &str) -> Vec<Command> {
    let query = normalize(query.trim());
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(i8, usize, Command)> = Command::all()
        .filter(|command| *command != Command::Search)
        .enumerate()
        .filter_map(|(order, command)| {
            let label = normalize(&command.label());
            let text = format!("{label} {}", normalize(command.menu().label()));
            if !words.iter().all(|word| text.contains(word)) {
                return None;
            }
            // « Renommer » before « Renommer le fichier… ».
            let rank = if label == query {
                -1
            } else if query.is_empty() || label.starts_with(&query) {
                0
            } else if label.split_whitespace().any(|word| word.starts_with(words[0])) {
                1
            } else {
                2
            };
            Some((rank, order, command))
        })
        .collect();
    found.sort_by_key(|(rank, order, _)| (*rank, *order));
    found.into_iter().map(|(_, _, command)| command).collect()
}

/// A gpui keystroke as macOS writes it, for example ⌘⇧Z.
pub fn display(keys: &str) -> String {
    let mut text = String::new();
    let mut parts: Vec<&str> = keys.split('-').collect();
    let key = parts.pop().unwrap_or_default();
    for modifier in parts {
        text.push_str(match modifier {
            "cmd" => "⌘",
            "shift" => "⇧",
            "alt" => "⌥",
            "ctrl" => "⌃",
            other => other,
        });
    }
    match key {
        "backspace" => text.push('⌫'),
        "delete" => text.push('⌦'),
        "enter" => text.push('↩'),
        "escape" => text.push_str("Échap"),
        "tab" => text.push('⇥'),
        "up" => text.push('↑'),
        "down" => text.push('↓'),
        "pageup" => text.push('⇞'),
        "pagedown" => text.push('⇟'),
        _ => text.push_str(&key.to_uppercase()),
    }
    text
}

/// The keys of the search of commands, then of files: whole, then shorter for a narrow bar.
const HELP: [[&str; 3]; 2] = [
    ["Rechercher une commande · Entrée pour lancer · ← → pour choisir · Échap pour fermer", "Entrée pour lancer · Échap pour fermer", "Échap pour fermer"],
    ["Ouvrir un fichier · Entrée pour ouvrir · ← → pour choisir · Échap pour fermer", "Entrée pour ouvrir · Échap pour fermer", "Échap pour fermer"],
];

impl Workbench {
    /// The shorter forms of the search's help, while the status bar shows it.
    pub(crate) fn search_help(&self) -> Option<[&'static str; 2]> {
        self.command_search.as_ref()?;
        HELP.iter().find(|help| self.status == help[0]).map(|help| [help[1], help[2]])
    }

    pub(super) fn open_command_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rename_input = None;
        self.number_input = None;
        self.add_palette = false;
        self.command_search = Some(CommandSearch::default());
        self.status = HELP[0][0].into();
        window.focus(&self.focus, cx);
    }

    /// Opens a file of the project by its name.
    pub(super) fn open_quick(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let kinds = match command {
            Command::QuickOpenScene => SCENES,
            Command::QuickOpenScript => SCRIPTS,
            _ => FILES,
        };
        self.open_command_search(window, cx);
        let files = crate::find_files::files(self.files.root(), "", kinds).iter().map(|file| file.to_string_lossy().into_owned()).collect();
        self.command_search = Some(CommandSearch { files: Some(files), ..Default::default() });
        self.status = HELP[1][0].into();
    }

    fn take_found(&mut self, found: Found, window: &mut Window, cx: &mut Context<Self>) {
        self.command_search = None;
        self.status.clear();
        let file = match found {
            Found::Command(command) => return self.run_command(command, window, cx),
            Found::File(file) => file,
        };
        let relative = Path::new(&file);
        match relative.extension().and_then(|extension| extension.to_str()) {
            Some("tscn") => {
                if let Err(error) = self.open_tab(relative) {
                    self.status = error;
                }
            }
            extension if crate::script::is_text(relative) && !(theme::godot() && extension == Some("tres")) => {
                let path = self.files.root().join(relative);
                self.open_script(&path, cx);
            }
            _ => {
                self.reveal_panel(crate::layout::Panel::Files, cx);
                self.files.unfold(relative.parent().unwrap_or(Path::new("")));
                if !crate::theme::godot() {
                    self.files.show(relative.parent().unwrap_or(Path::new("")).to_path_buf());
                }
                self.files.choose(self.files.name_of(relative));
                self.status = format!("{file} · choisi dans Fichiers");
            }
        }
    }

    /// Handles a key while the search is open. Returns false when it is closed.
    pub(super) fn command_search_key(
        &mut self,
        key: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(search) = self.command_search.as_mut() else {
            return false;
        };
        let count = search.found().len().min(SHOWN);
        if !matches!(key.key.as_str(), "left" | "up" | "right" | "down" | "tab") {
            // Other results: they show from the first one.
            self.workspace_controls.strips.borrow_mut().remove("search");
        }
        match key.key.as_str() {
            "escape" => {
                self.command_search = None;
                self.status.clear();
            }
            "enter" => {
                let chosen = search.found().into_iter().nth(search.selected);
                self.command_search = None;
                self.status.clear();
                if let Some(chosen) = chosen {
                    self.take_found(chosen, window, cx);
                }
            }
            "left" | "up" => search.selected = search.selected.saturating_sub(1),
            "right" | "down" | "tab" => {
                search.selected = (search.selected + 1).min(count.saturating_sub(1));
            }
            "backspace" | "delete" => {
                search.query.pop();
                search.selected = 0;
            }
            "v" if key.modifiers.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    search.query.push_str(text.trim());
                    search.selected = 0;
                }
            }
            _ if !key.modifiers.platform && !key.modifiers.control => {
                if let Some(text) = &key.key_char {
                    search.query.push_str(text);
                    search.selected = 0;
                }
            }
            _ => {}
        }
        true
    }

    /// The top bar while the search is open: the query, then the results.
    pub(super) fn command_search_bar(&self, search: &CommandSearch, cx: &mut Context<Self>) -> gpui::Div {
        let palette = theme::get();
        let results = search.found();
        let files = search.files.is_some();
        let hint = if files { "Nom du fichier…" } else { "Rechercher une commande…" };
        let empty = results.is_empty();
        let shown = results.into_iter().take(SHOWN).enumerate().map(|(index, found)| {
            // A command and its shortcut, or a file and its folder.
            let (label, shortcut) = match &found {
                Found::Command(command) => (command.label(), self.shortcut_text(*command)),
                Found::File(file) => match file.rsplit_once('/') {
                    Some((folder, name)) => (name.to_owned(), Some(folder.to_owned())),
                    None => (file.clone(), None),
                },
            };
            theme::control(label, index == search.selected)
                .flex_none()
                .gap_2()
                .children(shortcut.map(|shortcut| {
                    div().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(shortcut)
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.take_found(found.clone(), window, cx);
                    }),
                )
                .into_any_element()
        }).collect();
        div()
            .h(px(if theme::godot() { crate::godot::TITLE_BAR } else { TOOLBAR }))
            .flex_none()
            .w_full()
            .pl(px(86.))
            .pr_3()
            .flex()
            .items_center()
            .gap_2()
            .overflow_hidden()
            .bg(rgb(palette.chrome))
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .w(px(240.))
                    .h(theme::tall(28.))
                    .flex_none()
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(crate::theme::medium())
                    .bg(rgb(palette.field))
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .relative()
                    .children(self.point_of(format!("search:{hint}"), cx))
                    .when(search.query.is_empty(), |field| {
                        field.text_color(rgb(palette.muted)).child(hint)
                    })
                    .when(!search.query.is_empty(), |field| field.child(format!("{}▏", search.query))),
            )
            .when(empty, |bar| {
                bar.child(div().text_color(rgb(palette.muted)).child(if files { "Aucun fichier" } else { "Aucune commande" }))
            })
            .child(self.strip("search", Some(search.selected), (8., 1.), shown, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Panel;

    #[test]
    fn finds_commands_without_accents_and_ranks_label_prefixes_first() {
        assert_eq!(matches("renommer"), [Command::Rename, Command::RenameFile, Command::BatchRename]);
        assert_eq!(matches("RETABLIR"), [Command::Redo]);
        assert_eq!(matches("fenetre sortie"), [Command::TogglePanel(Panel::Output)]);
        // « Vue 3D » starts with the query; « 1 vue » only has a word that does.
        let views = matches("vue");
        assert_eq!(views[0], Command::TogglePanel(Panel::Viewport));
        assert!(views.contains(&Command::Views(1)));
        assert!(matches("zzz").is_empty());
        assert!(!matches("").contains(&Command::Search));
        assert_eq!(matches("").len(), Command::all().count() - 1);
    }

    #[test]
    fn finds_a_file_by_its_name_then_by_its_folder() {
        let files = ["enemy/enemy.gd", "enemy/enemy.tscn", "player/enemy_seen.gd", "player/player.gd", "stage/Épée.tscn"].map(str::to_owned);
        assert_eq!(matching_files("enemy", &files), ["enemy/enemy.gd", "enemy/enemy.tscn", "player/enemy_seen.gd"]);
        assert_eq!(matching_files("seen", &files), ["player/enemy_seen.gd"]);
        assert_eq!(matching_files("player gd", &files), ["player/player.gd", "player/enemy_seen.gd"]);
        assert_eq!(matching_files("epee", &files), ["stage/Épée.tscn"]);
        assert_eq!(matching_files("", &files).len(), 5);
        assert!(matching_files("zzz", &files).is_empty());
    }

    #[test]
    fn writes_shortcuts_as_macos_does() {
        assert_eq!(display("cmd-shift-z"), "⌘⇧Z");
        assert_eq!(display("backspace"), "⌫");
        assert_eq!(display("f3"), "F3");
        assert_eq!(display("shift-a"), "⇧A");
        assert_eq!(display("cmd-shift-down"), "⌘⇧↓");
    }
}
