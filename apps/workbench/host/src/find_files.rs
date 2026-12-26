//! Chercher dans les fichiers, as Godot's Find in Files: a text in every script
//! and shader of the project, the lines that hold it, and its replacement. An
//! open script is searched and changed as it is in the editor, without saving
//! it. The other files are written at once; one button takes that back.

use crate::inspector::{InputTarget, NumberInput};
use crate::layout::Panel;
use crate::script::buffer::{Pos, matches_in};
use crate::{Workbench, icons, theme};
use gpui::{ClickEvent, Context, Div, HighlightStyle, MouseButton, StyledText, UniformListScrollHandle, div, prelude::*, px, rgb, rgba, uniform_list};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Godot's own list for its search.
const KINDS: [&str; 3] = ["gd", "gdshader", "gdshaderinc"];
/// The lines kept at most.
const LIMIT: usize = 5_000;
/// The characters of a line shown at most.
const SHOWN: usize = 240;
const ROW: f32 = 22.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Query,
    Replace,
    Folder,
}

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq)]
struct Query {
    text: String,
    case: bool,
    word: bool,
    /// Only in this folder, from the project's.
    folder: String,
}

impl Query {
    fn matches(&self, line: &str) -> Vec<Range<usize>> {
        let mut found = matches_in(line, &self.text, self.case);
        if self.word {
            let letter = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            found.retain(|range| !letter(line[..range.start].chars().next_back()) && !letter(line[range.end..].chars().next()));
        }
        found
    }
}

/// A line that holds the text, and where.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    number: usize,
    text: String,
    spans: Vec<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    /// From the project folder.
    file: PathBuf,
    lines: Vec<Line>,
}

#[derive(Default)]
struct Results {
    files: Vec<Found>,
    /// More lines than the limit hold the text.
    cut: bool,
}

/// A file that a replacement changed.
struct Replaced {
    file: PathBuf,
    before: String,
    after: String,
}

#[derive(Default)]
pub(crate) struct FindFiles {
    query: Query,
    replacement: String,
    replacing: bool,
    results: Results,
    /// What the results are for; none before the first search.
    searched: Option<Query>,
    /// A search to start at the next frame, and the one under way.
    asked: bool,
    turn: usize,
    running: bool,
    undo: Vec<Replaced>,
    scroll: UniformListScrollHandle,
}

/// The files of these kinds, by extension, that Godot would see, in order.
pub(crate) fn files(root: &Path, folder: &str, kinds: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::from(folder)];
    while let Some(folder) = folders.pop() {
        if root.join(&folder).join(".gdignore").exists() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(root.join(&folder)) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') || name.to_string_lossy().starts_with("__workbench") {
                continue;
            }
            let path = folder.join(name);
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(path),
                Ok(kind) if kind.is_file() && path.extension().is_some_and(|extension| kinds.iter().any(|kind| extension == *kind)) => found.push(path),
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// Looks in every file. `open` holds the texts being edited, by file.
fn search(root: &Path, query: &Query, open: &HashMap<PathBuf, String>) -> Results {
    let mut results = Results::default();
    let mut count = 0;
    for file in files(root, &query.folder, &KINDS) {
        let text = match open.get(&file) {
            Some(text) => text.clone(),
            None => match std::fs::read_to_string(root.join(&file)) {
                Ok(text) => text,
                Err(_) => continue,
            },
        };
        let mut lines = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let spans = query.matches(line);
            if spans.is_empty() {
                continue;
            }
            if count == LIMIT {
                results.cut = true;
                break;
            }
            count += 1;
            lines.push(Line { number, text: line.to_owned(), spans });
        }
        if !lines.is_empty() {
            results.files.push(Found { file, lines });
        }
        if results.cut {
            break;
        }
    }
    results
}

/// `text` with the matches of these lines replaced, and how many were. A line
/// that is no longer the one found stays as it is.
fn replaced(text: &str, lines: &[Line], replacement: &str) -> (String, usize) {
    let mut out: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let mut count = 0;
    for line in lines {
        let Some(now) = out.get_mut(line.number).filter(|now| now.trim_end_matches('\r') == line.text) else { continue };
        for span in line.spans.iter().rev() {
            now.replace_range(span.clone(), replacement);
            count += 1;
        }
    }
    (out.join("\n"), count)
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The part of a line to show, without its indentation, and its matches there.
fn shown(line: &Line) -> (String, Vec<Range<usize>>) {
    let start = line.text.len() - line.text.trim_start().len();
    // A match far in a long line stays in view.
    let first = line.spans[0].start;
    let start = if first.saturating_sub(start) > SHOWN / 2 { line.text.floor_char_boundary(first - SHOWN / 4) } else { start.min(first) };
    let end = line.text.floor_char_boundary((start + SHOWN).min(line.text.len()));
    let spans = line.spans.iter().filter(|span| span.start < end).map(|span| span.start - start..span.end.min(end) - start);
    (line.text[start..end].to_owned(), spans.collect())
}

impl FindFiles {
    /// The rows of the list: each file, then its lines.
    fn rows(&self) -> Vec<(usize, Option<usize>)> {
        let files = self.results.files.iter().enumerate();
        files.flat_map(|(file, found)| std::iter::once((file, None)).chain((0..found.lines.len()).map(move |line| (file, Some(line))))).collect()
    }

    fn matches(&self) -> usize {
        self.results.files.iter().flat_map(|found| &found.lines).map(|line| line.spans.len()).sum()
    }

    fn summary(&self) -> String {
        let Some(searched) = &self.searched else { return String::new() };
        if self.running {
            return "Recherche…".into();
        }
        let count = self.matches();
        if count == 0 {
            return format!("Aucun résultat pour « {} ».", searched.text);
        }
        let more = if self.results.cut { ", arrêté aux 5 000 premières lignes" } else { "" };
        format!("{} dans {}{more}", plural(count, "résultat", "résultats"), plural(self.results.files.len(), "fichier", "fichiers"))
    }

    /// Whether a search is asked or under way, for the tests.
    pub(crate) fn busy(&self) -> bool {
        self.asked || self.running
    }

    /// The files and the lines found, from 1, for the tests.
    pub(crate) fn places(&self) -> Vec<(String, Vec<usize>)> {
        self.results.files.iter().map(|found| (found.file.display().to_string(), found.lines.iter().map(|line| line.number + 1).collect())).collect()
    }
}

impl Workbench {
    /// Shows the panel, with the text chosen in the script as the query.
    pub(crate) fn open_find_files(&mut self, replace: bool, cx: &mut Context<Self>) {
        let selected = self.script.open.as_ref().and_then(|open| open.buffer.selected_text()).filter(|text| !text.contains('\n'));
        if let Some(text) = selected.filter(|_| self.script.editing || self.panel_shown(self.script.panel())) {
            self.find_files.query.text = text;
        }
        self.find_files.replacing |= replace;
        self.script.editing = false;
        self.script.prompt_active = false;
        self.reveal_panel(Panel::Search, cx);
        self.number_input = Some(NumberInput { target: InputTarget::FindFiles(Field::Query), text: self.find_files.query.text.clone(), select_all: true });
    }

    /// Enter in a field: the query and the folder search again.
    pub(crate) fn finish_find_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        match field {
            Field::Query => self.find_files.query.text = text.to_owned(),
            Field::Replace => {
                self.find_files.replacement = text.to_owned();
                return Ok(());
            }
            Field::Folder => {
                let folder = text.trim().trim_start_matches("res://").trim_matches('/');
                if !self.files.absolute(Path::new(folder)).is_ok_and(|path| path.is_dir()) {
                    return Err(format!("Le dossier res://{folder} n’existe pas."));
                }
                self.find_files.query.folder = folder.to_owned();
            }
        }
        self.find_files.asked = true;
        Ok(())
    }

    /// Starts the search that was asked, in the background.
    pub(crate) fn follow_find_files(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.find_files.asked) {
            return;
        }
        self.find_files.turn += 1;
        self.find_files.searched = Some(self.find_files.query.clone());
        if self.find_files.query.text.is_empty() {
            self.find_files.results = Results::default();
            self.find_files.searched = None;
            self.find_files.running = false;
            return;
        }
        self.find_files.running = true;
        let (turn, query, root) = (self.find_files.turn, self.find_files.query.clone(), self.files.root().to_path_buf());
        let open = self.edited_scripts();
        let work = cx.background_spawn(async move { search(&root, &query, &open) });
        cx.spawn(async move |entity, cx| {
            let results = work.await;
            entity
                .update(cx, |this, cx| {
                    // A newer search replaces this one.
                    if this.find_files.turn == turn {
                        this.find_files.results = results;
                        this.find_files.running = false;
                        this.find_files.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }

    /// The scripts with edits, by their file from the project folder.
    fn edited_scripts(&self) -> HashMap<PathBuf, String> {
        let root = self.files.root();
        let open = self.script.every().filter(|open| open.buffer.dirty());
        open.filter_map(|open| Some((open.path.strip_prefix(root).ok()?.to_path_buf(), open.buffer.text()))).collect()
    }

    /// Opens the script of a result, its first match selected.
    fn show_found(&mut self, file: usize, line: usize, cx: &mut Context<Self>) {
        let Some(found) = self.find_files.results.files.get(file) else { return };
        let Some(line) = found.lines.get(line) else { return };
        let (path, number, span) = (self.files.root().join(&found.file), line.number, line.spans[0].clone());
        let from = self.script.open.as_ref().map(|open| (open.path.clone(), open.buffer.cursor));
        self.open_script(&path, cx);
        let Some(open) = self.script.open.as_mut().filter(|open| open.path == path) else { return };
        open.buffer.select(Pos::new(number, span.start), Pos::new(number, span.end));
        self.remember_place(from);
        self.script.editing = true;
    }

    /// Replaces in one line, in one file, or everywhere, and takes what was
    /// replaced off the list.
    fn replace_found(&mut self, file: Option<usize>, line: Option<usize>) {
        if self.busy() || self.properties.pending_edit.is_some() {
            self.status = "Attendez la fin de l’opération en cours.".into();
            return;
        }
        let replacement = self.find_files.replacement.clone();
        let mut results = std::mem::take(&mut self.find_files.results);
        let (mut undo, mut errors) = (Vec::new(), Vec::new());
        let (mut count, mut expected) = (0, 0);
        for (index, found) in results.files.iter_mut().enumerate() {
            if file.is_some_and(|file| file != index) {
                continue;
            }
            let lines = match line {
                Some(line) if line < found.lines.len() => vec![found.lines[line].clone()],
                Some(_) => continue,
                None => found.lines.clone(),
            };
            match self.replace_in(&found.file, &lines, &replacement) {
                Ok((done, replaced)) => {
                    count += done;
                    expected += lines.iter().map(|line| line.spans.len()).sum::<usize>();
                    undo.extend(replaced);
                    found.lines.retain(|line| !lines.contains(line));
                }
                Err(error) => errors.push(error),
            }
        }
        results.files.retain(|found| !found.lines.is_empty());
        self.find_files.results = results;
        let files = undo.len();
        if files > 0 {
            self.find_files.undo = undo;
        }
        let mut status = format!("{} dans {}.", plural(count, "remplacement", "remplacements"), plural(files, "fichier", "fichiers"));
        if count < expected {
            status.push_str(&format!(" {} ont changé depuis la recherche : relancez-la.", plural(expected - count, "résultat", "résultats")));
        }
        if !errors.is_empty() {
            status = format!("{status} {}", errors.join(" · "));
        }
        self.status = status;
    }

    fn replace_in(&mut self, file: &Path, lines: &[Line], replacement: &str) -> Result<(usize, Option<Replaced>), String> {
        let text = self.current_text(file)?;
        let (after, count) = replaced(&text, lines, replacement);
        if after == text {
            return Ok((count, None));
        }
        self.write_text(file, &after)?;
        Ok((count, Some(Replaced { file: file.to_path_buf(), before: text, after })))
    }

    /// The text of a script: as it is in the editor, or in its file.
    fn current_text(&self, file: &Path) -> Result<String, String> {
        let path = self.files.root().join(file);
        match self.script.every().find(|open| open.path == path) {
            Some(open) => Ok(open.buffer.text()),
            None => std::fs::read_to_string(&path).map_err(|error| format!("{} : {error}", file.display())),
        }
    }

    /// Changes an open script in its editor, or writes another file.
    fn write_text(&mut self, file: &Path, text: &str) -> Result<(), String> {
        let path = self.files.root().join(file);
        if let Some(open) = self.script.every_mut().find(|open| open.path == path) {
            open.buffer.replace_all(text);
            return Ok(());
        }
        let resource = format!("res://{}", file.display());
        self.check_file_free(&resource)?;
        if self.document.file_changed(&resource) {
            return Err(format!("{resource} attend l’enregistrement de la scène."));
        }
        self.write_script(&path, &resource, text).map_err(|error| format!("{} : {error}", file.display()))
    }

    /// Takes the last replacement back, in the files nothing changed since.
    fn undo_replacement(&mut self) {
        let mut kept = Vec::new();
        let mut count = 0;
        for change in std::mem::take(&mut self.find_files.undo) {
            let same = self.current_text(&change.file).is_ok_and(|text| text == change.after);
            if same && self.write_text(&change.file, &change.before).is_ok() {
                count += 1;
            } else {
                kept.push(change.file.display().to_string());
            }
        }
        self.status = format!("Remplacement annulé dans {}.", plural(count, "fichier", "fichiers"));
        if !kept.is_empty() {
            self.status.push_str(&format!(" Modifiés depuis, laissés tels quels : {}.", kept.join(", ")));
        }
        self.find_files.asked = true;
    }

    fn find_button(&self, name: &'static str, button: Div, cx: &mut Context<Self>, run: impl Fn(&mut Self) + 'static) -> gpui::Stateful<Div> {
        button.id(name).relative().flex_none().h(theme::tall(22.)).text_size(theme::text(11.)).children(self.property_point(format!("find:{name}"), cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                run(this);
                cx.notify();
            }),
        )
    }

    pub(crate) fn find_files_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let find = &self.find_files;
        let rows = Arc::new(find.rows());
        let replacing = find.replacing;
        let toggle = |icon: &str, tip: &'static str, on: bool| theme::icon_control(icon, on).id(tip).tooltip(theme::hint(tip));
        let case = self.find_button("case", div().child(toggle(icons::MATCH_CASE, "Sensible à la casse", find.query.case)), cx, |this| {
            this.find_files.query.case ^= true;
            this.find_files.asked = true;
        });
        let word = self.find_button("word", theme::control("Mot entier", find.query.word), cx, |this| {
            this.find_files.query.word ^= true;
            this.find_files.asked = true;
        });
        let mode = self.find_button("replacing", theme::control("Remplacer", replacing), cx, |this| this.find_files.replacing ^= true);
        let field = |field: Field, label: &'static str, value: String, point: &str, cx: &mut Context<Self>| {
            self.property_field(InputTarget::FindFiles(field), label, value, true, format!("find:{point}"), cx).flex_basis(px(130.)).max_w(px(320.))
        };
        let folder = format!("res://{}", find.query.folder);
        let bar = || div().flex().flex_none().flex_wrap().items_center().gap_1().px_2().pt_1();
        let any = !rows.is_empty() && !find.running;
        let undo = (!find.undo.is_empty()).then(|| self.find_button("undo", theme::control("Annuler le remplacement", false), cx, Self::undo_replacement));
        let all = theme::action(format!("Tout remplacer ({})", find.matches()), any);
        let all = self.find_button("all", all, cx, move |this| {
            if any {
                this.replace_found(None, None);
            }
        });
        let entity = cx.entity().downgrade();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.field))
            .child(self.pane_header(Panel::Search, find.summary(), None, cx))
            .child(bar().child(field(Field::Query, "Chercher", find.query.text.clone(), "query", cx)).child(case).child(word).child(field(Field::Folder, "Dans", folder, "folder", cx)).child(mode))
            .children(replacing.then(|| bar().child(field(Field::Replace, "Remplacer par", find.replacement.clone(), "replace", cx)).child(all)))
            .children(undo.map(|undo| bar().child(undo)))
            .child(
                uniform_list("find-results", rows.len(), move |range, _, cx| {
                    let Some(entity) = entity.upgrade() else { return Vec::new() };
                    entity.update(cx, |this, cx| range.map(|index| this.find_row(rows[index], cx)).collect())
                })
                .track_scroll(&find.scroll)
                .flex_1()
                .min_h_0()
                .w_full()
                .mt_1(),
            )
    }

    fn find_row(&self, (file, line): (usize, Option<usize>), cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let row = div().relative().h(theme::tall(ROW)).w_full().px_3().flex().items_center().gap_2().text_size(theme::text(12.)).hover(|row| row.bg(rgb(palette.hover)));
        let Some(found) = self.find_files.results.files.get(file) else { return row };
        let name = found.file.display().to_string();
        let act = |id: String, icon: &str, tip: &'static str, cx: &mut Context<Self>, run: fn(&mut Self, usize, Option<usize>)| {
            div().relative().flex_none().children(self.property_point(id.clone(), cx)).child(
                theme::icon_quiet(icon).id(id).size(theme::tall(18.)).tooltip(theme::hint(tip)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        run(this, file, line);
                        cx.notify();
                    }),
                ),
            )
        };
        let place = line.and_then(|line| found.lines.get(line)).map_or_else(|| name.clone(), |line| format!("{name}:{}", line.number + 1));
        let replace = self
            .find_files
            .replacing
            .then(|| act(format!("find:replace:{place}"), icons::EDIT, "Remplacer ici", cx, |this, file, line| this.replace_found(Some(file), line)));
        let leave = act(format!("find:leave:{place}"), icons::CLOSE, "Retirer de la liste", cx, |this, file, line| {
            let files = &mut this.find_files.results.files;
            match line {
                Some(line) => {
                    files[file].lines.remove(line);
                }
                None => files[file].lines.clear(),
            }
            files.retain(|found| !found.lines.is_empty());
        });
        let Some(line_index) = line else {
            let count: usize = found.lines.iter().map(|line| line.spans.len()).sum();
            return row
                .bg(rgb(palette.panel))
                .child(div().min_w_0().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
                .child(div().flex_1().text_color(rgb(palette.muted)).child(count.to_string()))
                .children(replace)
                .child(leave);
        };
        let Some(line) = found.lines.get(line_index) else { return row };
        let (text, spans) = shown(line);
        let mark = HighlightStyle { background_color: Some(rgba(palette.accent << 8 | 0x66).into()), ..Default::default() };
        row.child(div().w(px(44.)).flex_none().text_color(rgb(palette.muted)).child((line.number + 1).to_string()))
            .child(
                div()
                    .id(("find-line", file * LIMIT + line_index))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .font_family("Menlo")
                    .text_size(theme::text(11.))
                    .children(self.property_point(format!("find:line:{place}"), cx))
                    .child(StyledText::new(text).with_highlights(spans.into_iter().map(|span| (span, mark))))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_found(file, line_index, cx);
                        cx.notify();
                    })),
            )
            .children(replace)
            .child(leave)
    }
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    fn query(text: &str) -> Query {
        Query { text: text.into(), ..Query::default() }
    }

    fn project() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("a.gd", "var speed := 1\nvar Speed_max := speed\n"),
            ("b/c.gdshader", "uniform float speed;\n"),
            ("b/d.tscn", "speed"),
            (".hidden/e.gd", "speed"),
            ("skip/.gdignore", ""),
            ("skip/f.gd", "speed"),
        ] {
            let path = folder.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        folder
    }

    fn places(results: &Results) -> Vec<(String, Vec<(usize, usize)>)> {
        let lines = |found: &Found| found.lines.iter().flat_map(|line| line.spans.iter().map(|span| (line.number, span.start))).collect();
        results.files.iter().map(|found| (found.file.display().to_string(), lines(found))).collect()
    }

    #[test]
    fn searches_scripts_and_shaders_as_they_are_edited() {
        let folder = project();
        let found = search(folder.path(), &query("speed"), &HashMap::new());
        assert_eq!(places(&found), [("a.gd".into(), vec![(0, 4), (1, 4), (1, 17)]), ("b/c.gdshader".into(), vec![(0, 14)])]);
        let exact = search(folder.path(), &Query { case: true, word: true, ..query("Speed_max") }, &HashMap::new());
        assert_eq!(places(&exact), [("a.gd".into(), vec![(1, 4)])]);
        let whole = search(folder.path(), &Query { word: true, folder: "b".into(), ..query("SPEED") }, &HashMap::new());
        assert_eq!(places(&whole), [("b/c.gdshader".into(), vec![(0, 14)])]);
        let open = HashMap::from([(PathBuf::from("a.gd"), "speed".to_owned())]);
        assert_eq!(places(&search(folder.path(), &query("speed"), &open))[0], ("a.gd".into(), vec![(0, 0)]));
    }

    #[test]
    fn replaces_only_the_lines_that_are_still_there() {
        let text = "a a\r\nb\r\na";
        let line = |number, text: &str, spans: &[Range<usize>]| Line { number, text: text.into(), spans: spans.to_vec() };
        let lines = [line(0, "a a", &[0..1, 2..3]), line(2, "a!", &[0..1])];
        assert_eq!(replaced(text, &lines, "long"), ("long long\r\nb\r\na".into(), 2));
    }

    #[test]
    fn shows_a_match_far_in_a_long_line() {
        let text = format!("\t{}é target", "x".repeat(1000));
        let at = text.find("target").unwrap();
        let (shown, spans) = shown(&Line { number: 0, text, spans: vec![at..at + 6] });
        assert_eq!(&shown[spans[0].clone()], "target");
        assert!(shown.len() <= SHOWN);
    }
}
