//! Godot's script and shader editors, for its interface: the menus and the
//! file's name in a bar, the open files in a list, over a script's methods, the
//! text with its small map, then the zoom and the cursor's place. Sizes and
//! words come from Godot 4.8.

use super::buffer::gestures::{Gesture, follow_lines};
use super::diagnostics::Severity;
use super::outline::{Language, Outline};
use super::{highlight, navigate};
use super::{OpenScript, Pos, ScriptEditor};
use crate::commands::Command;
use crate::workspaces::DragLabel;
use crate::file_actions::NewFile;
use crate::inspector::InputTarget;
use crate::popup::Entry;
use crate::{Workbench, keys as shortcuts, layout::Panel, theme};
use crate::system::PathText as _;
use gpui::{
    App, Bounds, ClipboardItem, Context, Div, Focusable as _, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Stateful, Window, canvas, div, fill, point,
    prelude::*, px, rgb, rgba, size,
};
use gpui_component::input::{Copy, Cut, Paste, SelectAll};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const DOCUMENTATION: &str = "https://docs.godotengine.org/en/4.8";
const SHADERS: &str = "/tutorials/shaders/shader_reference/index.html";
/// The width of Godot's list, and of its small map.
const LIST: f32 = 200.;
const MAP: f32 = 80.;
/// The size of a character on the small map, and from a line to the next.
const MAP_CHARACTER: (f32, f32) = (0.5, 1.);
const MAP_LINE: f32 = 1.5;
/// Under this width, the bar keeps only its menus, and the map goes.
const NARROW: f32 = 480.;
const ZOOMS: [u16; 8] = [50, 75, 90, 100, 110, 125, 150, 200];
const RECENT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    File,
    Edit,
    Search,
    Goto,
    Recent,
    Line,
    Folding,
    Indentation,
    Case,
    Bookmarks,
    Breakpoints,
    Debug,
    Zoom,
    /// An open file of the list.
    Document(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    /// Another menu, in place of the one shown.
    Menu(Menu),
    /// A new file, or one of the project: a shader, or an include.
    New(bool),
    Load(bool),
    Recent(PathBuf),
    Reopen,
    Save,
    SaveAs,
    SaveAll,
    /// A file of the list, by its place.
    CloseOne(usize),
    CloseOthers(usize),
    CloseBelow(usize),
    CloseAll,
    CopyPath(usize),
    CopyUid(String),
    ShowInFiles(usize),
    Move(usize, bool),
    Sort,
    Close,
    Undo(bool),
    Cut,
    Copy,
    Paste,
    SelectAll,
    Text(Gesture),
    Comment,
    Wrap,
    Fold,
    FoldAll(bool),
    Find,
    FindStep(bool),
    Replace,
    FindFiles(bool),
    Line,
    Bookmark,
    BookmarkStep(bool),
    ClearBookmarks,
    BreakpointStep(bool),
    ClearBreakpoints,
    Function,
    Definition,
    Complete,
    Format,
    /// Godot's documentation on the word at the cursor.
    Help,
    Run(Command),
    Zoom(u16),
    /// The next size, or the one before.
    ZoomStep(bool),
}

/// Godot's keys in both editors, on macOS. The menus show them too.
const KEYS: &[(&str, Act)] = &[
    ("cmd-n", Act::New(false)),
    ("cmd-shift-t", Act::Reopen),
    ("cmd-alt-s", Act::Save),
    ("cmd-ctrl-s", Act::SaveAll),
    ("cmd-w", Act::Close),
    ("cmd-z", Act::Undo(false)),
    ("cmd-shift-z", Act::Undo(true)),
    ("cmd-x", Act::Cut),
    ("cmd-c", Act::Copy),
    ("cmd-v", Act::Paste),
    ("cmd-a", Act::SelectAll),
    ("cmd-shift-c", Act::Text(Gesture::DuplicateSelection)),
    ("cmd-shift-down", Act::Text(Gesture::DuplicateLines)),
    ("alt-z", Act::Wrap),
    ("alt-up", Act::Text(Gesture::MoveUp)),
    ("alt-down", Act::Text(Gesture::MoveDown)),
    ("shift-tab", Act::Text(Gesture::Unindent)),
    ("cmd-shift-k", Act::Text(Gesture::DeleteLines)),
    ("cmd-shift-j", Act::Text(Gesture::JoinLines)),
    ("cmd-k", Act::Comment),
    ("cmd-ctrl-f", Act::Fold),
    ("cmd-alt-t", Act::Text(Gesture::TrimSpaces)),
    ("cmd-shift-y", Act::Text(Gesture::ToSpaces)),
    ("cmd-shift-i", Act::Text(Gesture::ToTabs)),
    ("cmd-f", Act::Find),
    ("cmd-g", Act::FindStep(true)),
    ("cmd-shift-g", Act::FindStep(false)),
    ("cmd-alt-f", Act::Replace),
    ("cmd-shift-f", Act::FindFiles(false)),
    ("cmd-shift-r", Act::FindFiles(true)),
    ("cmd-l", Act::Line),
    ("cmd-alt-b", Act::Bookmark),
    ("cmd-alt-shift-b", Act::BookmarkStep(true)),
    ("cmd-=", Act::ZoomStep(true)),
    ("cmd--", Act::ZoomStep(false)),
    ("cmd-0", Act::Zoom(100)),
    ("shift-f4", Act::Text(Gesture::Uppercase)),
    ("shift-f5", Act::Text(Gesture::Lowercase)),
    ("shift-f6", Act::Text(Gesture::Capitalize)),
];

const SHADER_KEYS: &[(&str, Act)] = &[
    ("cmd-shift-n", Act::New(true)),
    ("cmd-o", Act::Load(false)),
    ("cmd-shift-o", Act::Load(true)),
    ("cmd-shift-b", Act::BookmarkStep(false)),
];

/// On macOS, ⇧⌘B sets a breakpoint, though Godot also writes it beside the previous
/// bookmark. Elsewhere, Godot has F9 for the breakpoint.
const SCRIPT_KEYS: &[(&str, Act)] = &[
    ("alt-r", Act::Text(Gesture::Region)),
    ("cmd-ctrl-j", Act::Function),
    (if shortcuts::MAC { "cmd-shift-b" } else { "f9" }, Act::Run(Command::ToggleBreakpoint)),
    ("cmd-shift-f9", Act::ClearBreakpoints),
    ("ctrl-.", Act::BreakpointStep(true)),
    ("ctrl-,", Act::BreakpointStep(false)),
    ("ctrl-space", Act::Complete),
    ("alt-shift-space", Act::Help),
    ("alt-shift-f", Act::Format),
];

/// Godot's documentation on a name of the language, or its list of classes:
/// nothing else of the text leaves the editor.
fn help_page(word: &str) -> String {
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        format!("{DOCUMENTATION}/classes/index.html")
    } else {
        format!("{DOCUMENTATION}/search.html?q={word}")
    }
}

const PREVIOUS_BOOKMARK: &[(&str, Act)] = &[("cmd-shift-b", Act::BookmarkStep(false))];

fn keys(shaders: bool) -> impl Iterator<Item = &'static (&'static str, Act)> {
    let bookmark = if shaders || shortcuts::MAC { &[] } else { PREVIOUS_BOOKMARK };
    KEYS.iter().chain(if shaders { SHADER_KEYS } else { SCRIPT_KEYS }).chain(bookmark)
}

/// A file of the list, dragged to another place.
struct FileDrag(usize);

/// The tag of an editor's controls, for the tests.
fn tag(shaders: bool) -> &'static str {
    if shaders { "shader" } else { "script" }
}

/// What macOS and the editor already do with the keys above.
fn native(act: &Act) -> bool {
    matches!(act, Act::Undo(_) | Act::Cut | Act::Copy | Act::Paste | Act::SelectAll | Act::Complete)
}

/// The colored characters of a line on the small map: from, to, color.
type MapLine = Vec<(usize, usize, u32)>;
/// A text by its file and its version, and what its map shows.
type Kept = (PathBuf, u64, Rc<Vec<MapLine>>);

/// What each of the two panels keeps, in Godot's interface.
pub(crate) struct CodeUi {
    pub(crate) menu: Option<(Menu, Point<Pixels>)>,
    pub(crate) pane: Bounds<Pixels>,
    pub(crate) listed: bool,
    pub(crate) filter: String,
    /// The filter of the methods, and whether they are sorted by name.
    pub(crate) methods: String,
    sorted: bool,
    /// The places left, for the two arrows, and the one of the last frame.
    pub(super) back: Vec<(PathBuf, Pos)>,
    pub(super) forward: Vec<(PathBuf, Pos)>,
    pub(super) last: Option<(PathBuf, Pos)>,
    /// The errors or the warnings, listed under the text.
    problems: Option<Severity>,
    pub(crate) zoom: u16,
    pub(crate) wrap: bool,
    /// The files closed, the last one at the end, and those shown, the last one first.
    closed: Vec<PathBuf>,
    recent: Vec<PathBuf>,
    map: RefCell<Option<Kept>>,
    pub(crate) map_bounds: Bounds<Pixels>,
    map_held: bool,
}

impl Default for CodeUi {
    fn default() -> Self {
        Self {
            menu: None,
            pane: Bounds::default(),
            listed: true,
            filter: String::new(),
            methods: String::new(),
            sorted: false,
            back: Vec::new(),
            forward: Vec::new(),
            last: None,
            problems: None,
            zoom: 100,
            wrap: false,
            closed: Vec::new(),
            recent: Vec::new(),
            map: RefCell::default(),
            map_bounds: Bounds::default(),
            map_held: false,
        }
    }
}

impl CodeUi {
    pub(super) fn scale(&self) -> f32 {
        f32::from(self.zoom) / 100.
    }

    pub(super) fn closed(&mut self, path: &Path) {
        self.closed.retain(|closed| closed != path);
        self.closed.push(path.to_path_buf());
    }

    /// A place left for another one, for the arrows.
    pub(super) fn leave(&mut self, place: (PathBuf, Pos)) {
        if self.back.last() != Some(&place) {
            self.back.push(place);
        }
        // The next frame does not count this move again.
        self.last = None;
        self.forward.clear();
    }

    /// Before each frame: another file than at the last one is a place left.
    fn follow(&mut self, shown: Option<(&Path, Pos)>) {
        let Some((path, pos)) = shown else { return };
        if self.last.as_ref().is_none_or(|(last, _)| last != path) {
            if let Some(last) = self.last.take() {
                self.leave(last);
            }
            self.recent.retain(|recent| recent != path);
            self.recent.insert(0, path.to_path_buf());
            self.recent.truncate(RECENT);
        }
        self.last = Some((path.to_path_buf(), pos));
    }

    /// The colored spans of a text, read again when it changes.
    fn map_of(&self, open: &OpenScript) -> Rc<Vec<MapLine>> {
        let mut kept = self.map.borrow_mut();
        let version = open.buffer.version();
        if let Some((path, at, lines)) = kept.as_ref()
            && (path, *at) == (&open.path, version)
        {
            return lines.clone();
        }
        let lines = Rc::new(map_lines(open.buffer.lines(), open.language));
        *kept = Some((open.path.clone(), version, lines.clone()));
        lines
    }
}

/// The words of each line, by their columns, a tab counting for four.
fn map_lines(lines: &[String], language: Language) -> Vec<MapLine> {
    let text = lines.join("\n");
    let colors = highlight::lines(&text, language);
    lines
        .iter()
        .zip(colors)
        .map(|(line, spans)| {
            let mut words: MapLine = Vec::new();
            let mut column = 0;
            let mut spans = spans.into_iter().peekable();
            for (byte, c) in line.char_indices() {
                while spans.next_if(|(range, _)| range.end <= byte).is_some() {}
                if !c.is_whitespace() {
                    let role = spans.peek().filter(|(range, _)| range.contains(&byte)).map_or(highlight::Role::Text, |(_, role)| *role);
                    match words.last_mut() {
                        Some((_, to, color)) if *to == column && *color == role.color() => *to += 1,
                        _ => words.push((column, column + 1, role.color())),
                    }
                }
                column += if c == '\t' { 4 } else { 1 };
            }
            words
        })
        .collect()
}

/// The first line of the small map, when the text is longer than it.
fn map_start(lines: usize, rows: usize, top: f64, visible: f64) -> f64 {
    let hidden = lines.saturating_sub(rows) as f64;
    let scrolls = (lines as f64 - visible).max(1.);
    (top / scrolls).clamp(0., 1.) * hidden
}

/// The blocks of a shader that fold: from the line of their `{` to the one of
/// their `}`. Braces in comments do not count.
pub(super) fn blocks(text: &str) -> Vec<(usize, usize)> {
    let mut opened = Vec::new();
    let mut found = Vec::new();
    let mut comment = false;
    for (row, line) in text.split('\n').enumerate() {
        let bytes = line.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            let two = &bytes[at..(at + 2).min(bytes.len())];
            match two {
                b"*/" if comment => {
                    comment = false;
                    at += 1;
                }
                _ if comment => {}
                b"//" => break,
                b"/*" => {
                    comment = true;
                    at += 1;
                }
                [b'{', ..] => opened.push(row),
                [b'}', ..] => found.extend(opened.pop().filter(|start| row > start + 1).map(|start| (start, row))),
                _ => {}
            }
            at += 1;
        }
    }
    found.sort_unstable();
    found.dedup_by_key(|(start, _)| *start);
    found
}

/// The parts of a script that fold: what is deeper than its first line, a run
/// of comments, and a region. Each ends before the line given last.
pub(super) fn script_blocks(text: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut found = Vec::new();
    let mut close = |start: usize, last: usize| {
        if last > start {
            found.push((start, last + 1));
        }
    };
    // The lines still open, with their depth, and the last line of code.
    let mut opened: Vec<(usize, usize)> = Vec::new();
    let mut last = 0;
    let mut comments: Option<(usize, usize)> = None;
    let mut regions = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let code = line.trim_start();
        let comment = code.starts_with('#');
        match &mut comments {
            Some((_, end)) if comment && *end + 1 == row && !code.starts_with("#region") && !code.starts_with("#endregion") => *end = row,
            _ => {
                if let Some((start, end)) = comments.take() {
                    close(start, end);
                }
                if code.starts_with("#region") {
                    regions.push(row);
                } else if code.starts_with("#endregion") {
                    if let Some(start) = regions.pop() {
                        close(start, row);
                    }
                } else if comment {
                    comments = Some((row, row));
                }
            }
        }
        if code.is_empty() || comment {
            continue;
        }
        let depth = column(line, line.len() - code.len());
        while let Some(&(start, at)) = opened.last().filter(|(_, at)| *at >= depth) {
            debug_assert!(at >= depth);
            close(start, last);
            opened.pop();
        }
        opened.push((row, depth));
        last = row;
    }
    if let Some((start, end)) = comments {
        close(start, end);
    }
    for (start, _) in opened {
        close(start, last);
    }
    found.sort_unstable();
    found
}

/// The column Godot writes: from 1, a tab counting for four.
fn column(line: &str, byte: usize) -> usize {
    1 + line[..byte].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>()
}

impl ScriptEditor {
    /// The files of one of the two editors, and the place of the one shown.
    fn list_of(&self, shaders: bool) -> (Vec<&OpenScript>, usize) {
        if self.shaders == shaders { (self.scripts().collect(), self.place) } else { self.aside.list() }
    }

    fn shown_of(&self, shaders: bool) -> Option<&OpenScript> {
        if self.shaders == shaders { self.open.as_ref() } else { self.aside.open.as_ref() }
    }

    pub(crate) fn ui_of(&self, shaders: bool) -> &CodeUi {
        if self.shaders == shaders { &self.ui } else { &self.aside.ui }
    }

    pub(crate) fn ui_mut(&mut self, shaders: bool) -> &mut CodeUi {
        if self.shaders == shaders { &mut self.ui } else { &mut self.aside.ui }
    }

    /// Closes the menu of either editor. False when none was open.
    pub(crate) fn close_menu(&mut self) -> bool {
        self.ui.menu.take().or(self.aside.ui.menu.take()).is_some()
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.ui.menu.is_some() || self.aside.ui.menu.is_some()
    }

    /// Changes the order of the files; the one shown stays.
    pub(super) fn arrange(&mut self, change: impl FnOnce(&mut Vec<OpenScript>)) {
        let Some(open) = self.open.take() else { return };
        let shown = open.path.clone();
        let mut all = std::mem::take(&mut self.others);
        all.insert(self.place, open);
        change(&mut all);
        self.place = all.iter().position(|open| open.path == shown).unwrap_or_default();
        self.open = Some(all.remove(self.place));
        self.others = all;
        self.armed = None;
    }
}

impl Workbench {
    /// Before each frame: the arrows follow the files shown, the bookmarks their lines.
    pub(crate) fn follow_code(&mut self) {
        let script = &mut self.script;
        script.ui.follow(script.open.as_ref().map(|open| (open.path.as_path(), open.buffer.cursor)));
        script.aside.ui.follow(script.aside.open.as_ref().map(|open| (open.path.as_path(), open.buffer.cursor)));
        for open in script.every_mut().filter(|open| !open.bookmarks.is_empty()) {
            let version = open.buffer.version();
            if let Some((_, before)) = open.bookmarked.as_ref().filter(|(kept, _)| *kept != version) {
                follow_lines(&mut open.bookmarks, before, open.buffer.lines());
            } else if open.bookmarked.is_some() {
                continue;
            }
            open.bookmarked = Some((version, open.buffer.lines().to_vec()));
        }
    }

    /// The shortcuts of Godot's code editors, while one has the keys.
    pub(super) fn code_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !(theme::godot() && self.script.editing) {
            return false;
        }
        let act = keys(self.script.shaders).find(|(keys, act)| {
            !native(act) && Keystroke::parse_with_os(&self.key_equivalents.apply(&shortcuts::code(keys)), gpui::OperatingSystem::Mac).is_ok_and(|keys| keys.modifiers == key.modifiers && keys.key == key.key)
        });
        let Some((_, act)) = act else { return false };
        self.code_act(act.clone(), window, cx);
        true
    }

    /// Runs an entry of the menus, or its shortcut.
    pub(crate) fn code_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.script.ui.menu.take().map(|(_, at)| at);
        // The text keeps the keys after a menu, unless a field takes them.
        self.script.editing = self.script.open.is_some();
        match act {
            Act::Menu(menu) => self.script.ui.menu = at.map(|at| (menu, at)),
            Act::New(include) => {
                self.script.editing = false;
                window.focus(&self.focus, cx);
                let new = if include { NewFile::ShaderInclude } else if self.script.shaders { NewFile::Shader } else { NewFile::Script };
                self.name_new_file(new, cx);
            }
            Act::Load(include) => self.load_code(include, cx),
            Act::Recent(path) => self.open_script(&path, cx),
            Act::Reopen => {
                while let Some(path) = self.script.ui.closed.pop() {
                    if path.is_file() && self.script.find(&path).is_none() {
                        self.open_script(&path, cx);
                        return;
                    }
                }
                self.status = "Aucun fichier fermé à rouvrir.".into();
            }
            Act::Save => {
                self.save_script();
            }
            Act::SaveAs => self.ask_code_file(cx),
            Act::SaveAll => {
                if self.save_scripts() {
                    self.status = "Fichiers enregistrés.".into();
                }
            }
            Act::Close => self.close_shown_script(),
            Act::CloseOne(index) => self.close_script(index),
            Act::CloseOthers(kept) => self.close_files(|index| index != kept),
            Act::CloseBelow(last) => self.close_files(|index| index > last),
            Act::CloseAll => self.close_files(|_| true),
            Act::CopyPath(index) => {
                if let Some(open) = self.script.scripts().nth(index) {
                    cx.write_to_clipboard(ClipboardItem::new_string(open.resource.clone()));
                }
            }
            Act::CopyUid(uid) => cx.write_to_clipboard(ClipboardItem::new_string(uid)),
            Act::ShowInFiles(index) => {
                let file = self.script.scripts().nth(index).and_then(|open| open.path.strip_prefix(self.files.root()).ok()).map(Path::to_path_buf);
                if let Some(file) = file {
                    self.reveal_panel(Panel::Files, cx);
                    self.files.filter_by("");
                    self.files.unfold(file.parent().unwrap_or(Path::new("")));
                    self.files.refresh();
                    self.files.choose(self.files.name_of(&file));
                }
            }
            Act::Move(index, down) => {
                let to = if down { index + 1 } else { index.wrapping_sub(1) };
                self.script.arrange(|all| {
                    if index < all.len() && to < all.len() {
                        all.swap(index, to);
                    }
                });
                self.remember_tabs();
            }
            Act::Sort => {
                self.script.arrange(|all| all.sort_by_key(|open| open.path.file_name().map(|name| name.to_string_lossy().to_lowercase())));
                self.remember_tabs();
            }
            Act::Undo(redo) => self.script_undo(redo, window, cx),
            Act::Cut => self.code_action(&Cut, window, cx),
            Act::Copy => self.code_action(&Copy, window, cx),
            Act::Paste => self.code_action(&Paste, window, cx),
            Act::SelectAll => self.code_action(&SelectAll, window, cx),
            Act::Text(gesture) => {
                if let Some(open) = self.script.open.as_mut() {
                    open.buffer.gesture(gesture);
                }
            }
            Act::Comment => {
                if let Some(open) = self.script.open.as_mut()
                    && let Some(mark) = open.language.comment()
                {
                    open.buffer.toggle_comment(mark);
                }
            }
            Act::Wrap => {
                self.script.ui.wrap = !self.script.ui.wrap;
                let wrap = self.script.ui.wrap;
                for component in self.script.scripts().filter_map(|open| open.component.as_ref()) {
                    component.state.update(cx, |state, cx| state.set_soft_wrap(wrap, window, cx));
                }
            }
            Act::Fold | Act::FoldAll(_) => self.fold_code(&act, cx),
            Act::Find => self.open_find(false),
            Act::Replace => self.open_find(true),
            Act::FindStep(forward) => self.find_step(forward),
            Act::FindFiles(replace) => self.open_find_files(replace, cx),
            Act::Line => self.open_goto_line(),
            Act::Bookmark => {
                if let Some(open) = self.script.open.as_mut() {
                    let line = open.buffer.cursor.line;
                    match open.bookmarks.binary_search(&line) {
                        Ok(at) => drop(open.bookmarks.remove(at)),
                        Err(at) => open.bookmarks.insert(at, line),
                    }
                    open.bookmarked = Some((open.buffer.version(), open.buffer.lines().to_vec()));
                }
            }
            Act::BookmarkStep(forward) => {
                let Some(open) = self.script.open.as_ref() else { return };
                let (line, marks) = (open.buffer.cursor.line, &open.bookmarks);
                let next = if forward { marks.iter().find(|mark| **mark > line).or(marks.first()) } else { marks.iter().rev().find(|mark| **mark < line).or(marks.last()) };
                match next.copied() {
                    Some(line) => self.place_cursor(Pos::new(line, 0)),
                    None => self.status = "Aucun signet.".into(),
                }
            }
            Act::ClearBookmarks => {
                if let Some(open) = self.script.open.as_mut() {
                    open.bookmarks.clear();
                }
            }
            Act::BreakpointStep(forward) => {
                let Some(open) = self.script.open.as_ref() else { return };
                let (line, mut marks) = (open.buffer.cursor.line, self.debugger.breakpoints.of(&open.resource));
                marks.sort_unstable();
                let next = if forward { marks.iter().find(|mark| **mark > line).or(marks.first()) } else { marks.iter().rev().find(|mark| **mark < line).or(marks.last()) };
                match next.copied() {
                    Some(line) => self.place_cursor(Pos::new(line, 0)),
                    None => self.status = "Aucun point d’arrêt dans ce script.".into(),
                }
            }
            Act::ClearBreakpoints => self.clear_breakpoints(),
            Act::Function => self.open_goto_function(),
            Act::Definition => self.go_to_definition(cx),
            Act::Complete => {
                self.refresh_completion(true, cx);
            }
            Act::Format => self.format_script(),
            Act::Help => {
                let word = self.script.open.as_ref().map(|open| navigate::word_at(open.buffer.line(open.buffer.cursor.line), open.buffer.cursor.col).to_owned()).unwrap_or_default();
                cx.open_url(&help_page(&word));
            }
            Act::Run(command) => self.run_command(command, window, cx),
            Act::Zoom(zoom) => self.script.ui.zoom = zoom,
            Act::ZoomStep(larger) => {
                // Godot adds or takes one point of its 14-point font.
                let zoom = i32::from(self.script.ui.zoom);
                self.script.ui.zoom = (zoom + if larger { 7 } else { -7 }).clamp(25, 300) as u16;
            }
        }
    }

    fn code_action(&mut self, action: &dyn gpui::Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(component) = self.script.open.as_ref().and_then(|open| open.component.as_ref()) else { return };
        component.state.focus_handle(cx).dispatch_action(action, window, cx);
        self.script_component_changed(cx);
    }

    /// Folds the block around the cursor, or opens it, or does so for every block.
    fn fold_code(&mut self, act: &Act, cx: &mut App) {
        let Some(open) = self.script.open.as_mut() else { return };
        let Some(component) = open.component.as_ref() else { return };
        let line = open.buffer.cursor.line;
        let text = open.buffer.text_lf();
        let around = match open.language {
            Language::Shader => blocks(&text),
            Language::Script => script_blocks(&text),
            other => Outline::read(&text, other).scopes.into_iter().map(|scope| (scope.start, scope.end)).collect(),
        }
        .into_iter().rfind(|(start, end)| (*start..*end + usize::from(open.shader)).contains(&line));
        component.state.update(cx, |state, cx| match act {
            Act::FoldAll(true) => state.fold_all(cx),
            Act::FoldAll(false) => state.unfold_all(cx),
            _ => {
                if let Some((start, _)) = around {
                    let folded = state.display_map().is_folded_at(start);
                    state.set_folded(start, !folded, cx);
                }
            }
        });
        // The cursor does not stay on a hidden line.
        if let (Act::Fold, Some((start, end))) = (act, around)
            && line > start
            && line < end
        {
            let end = open.buffer.line(start).len();
            open.buffer.set_cursor(Pos::new(start, end), false);
        }
    }

    /// Closes files of the list. Those with edits stay open.
    fn close_files(&mut self, goes: impl Fn(usize) -> bool) {
        let count = self.script.scripts().count();
        let mut kept = 0;
        for index in (0..count).rev().filter(|index| goes(*index)) {
            if self.script.scripts().nth(index).is_some_and(|open| open.buffer.dirty()) {
                kept += 1;
            } else {
                self.close_script(index);
            }
        }
        if kept > 0 {
            self.status = format!("{kept} fichier{} pas enregistré{} : fermez-le{} à part.", if kept > 1 { "s ne sont" } else { " n’est" }, if kept > 1 { "s" } else { "" }, if kept > 1 { "s" } else { "" });
        }
    }

    fn load_code(&mut self, include: bool, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Ouvrir".into()) });
        cx.spawn(async move |entity, cx| {
            let Some(path) = answer.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next()) else { return };
            let _ = entity.update(cx, |this, cx| {
                let wanted = if include { "gdshaderinc" } else if this.script.shaders { "gdshader" } else { "gd" };
                if path.extension().is_none_or(|extension| extension != wanted) || !path.starts_with(this.files.root()) {
                    this.status = format!("Choisissez un fichier .{wanted} du projet.");
                } else {
                    this.open_script(&path, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ask_code_file(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.script.open.as_ref() else { return };
        let from = open.path.clone();
        let answer = cx.prompt_for_new_path(from.parent().unwrap_or(self.files.root()), from.file_name().and_then(|name| name.to_str()));
        cx.spawn(async move |entity, cx| {
            let Some(path) = answer.await.ok().and_then(Result::ok).flatten() else { return };
            let _ = entity.update(cx, |this, cx| {
                if let Err(error) = this.save_code_as(&from, &path) {
                    this.status = error;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Writes an open file under another name, which it is from now on. The
    /// file it came from keeps its last saved text.
    pub(crate) fn save_code_as(&mut self, from: &Path, to: &Path) -> Result<(), String> {
        let root = self.files.root().to_path_buf();
        let relative = to.strip_prefix(&root).map_err(|_| "Choisissez un fichier du projet.".to_owned())?.to_path_buf();
        if to.extension() != from.extension() {
            return Err(format!("Le nom doit finir par .{}.", from.extension().unwrap_or_default().to_string_lossy()));
        }
        if to != from && self.script.every().any(|open| open.path == to) {
            return Err(format!("{} est ouvert : fermez-le d’abord.", relative.slashed()));
        }
        let Some(open) = self.script.every_mut().find(|open| open.path == from) else { return Ok(()) };
        if to != from {
            let text = open.buffer.text();
            // The preview's copy of the project needs the file too.
            std::fs::write(to, &text).and_then(|()| std::fs::write(self.preview.join(&relative), &text)).map_err(|error| format!("Impossible d’enregistrer {}. {error}", relative.slashed()))?;
            open.path = to.to_path_buf();
            open.resource = format!("res://{}", relative.slashed());
            open.checking = None;
            open.analyzed = None;
            self.files.refresh();
            self.remember_tabs();
        }
        if self.save_script_at(to) { Ok(()) } else { Err(std::mem::take(&mut self.status)) }
    }

    fn code_entries(&self, menu: Menu) -> Vec<Entry<Act>> {
        let shaders = self.script.shaders;
        let keys = |act: &Act| keys(shaders).find(|(_, other)| other == act).map(|(keys, _)| shortcuts::display(&self.key_equivalents.apply(&shortcuts::code(keys))));
        let entry = |label: &str, act: Act| Entry { keys: keys(&act), ..Entry::new(label, act) };
        let more = |label: &str, menu: Menu| Entry { more: true, ..Entry::new(label, Act::Menu(menu)) };
        let line = |entry: Entry<Act>| Entry { line: true, ..entry };
        let open = self.script.open.as_ref();
        let some = open.is_some();
        let selected = open.is_some_and(|open| open.buffer.selection().is_some());
        let text = |label: &str, gesture: Gesture| entry(label, Act::Text(gesture)).when(some);
        match menu {
            Menu::File => {
                let mut entries = if shaders {
                    vec![
                        entry("Nouveau shader…", Act::New(false)),
                        entry("Nouvelle inclusion de shader…", Act::New(true)),
                        entry("Charger un shader…", Act::Load(false)),
                        entry("Charger une inclusion de shader…", Act::Load(true)),
                    ]
                } else {
                    vec![entry("Nouveau script…", Act::New(false)), entry("Ouvrir…", Act::Load(false))]
                };
                entries.extend([
                    entry("Rouvrir le fichier fermé", Act::Reopen).when(!self.script.ui.closed.is_empty()),
                    more("Ouvrir un fichier récent", Menu::Recent).when(!self.script.ui.recent.is_empty()),
                    line(entry("Enregistrer", Act::Save).when(some)),
                    entry("Enregistrer sous…", Act::SaveAs).when(some),
                    entry("Tout enregistrer", Act::SaveAll).when(self.script_dirty()),
                    line(entry("Fermer", Act::Close).when(some)),
                    entry("Fermer tout", Act::CloseAll).when(some),
                ]);
                if !shaders {
                    // Not in Godot, which does not format scripts.
                    entries.push(line(entry("Formater avec gdtidy", Act::Format).when(some)));
                }
                entries
            }
            Menu::Recent => self.script.ui.recent.iter().map(|path| entry(&path.strip_prefix(self.files.root()).unwrap_or(path).display().to_string(), Act::Recent(path.clone()))).collect(),
            Menu::Edit => {
                let mut entries = vec![
                entry("Annuler", Act::Undo(false)).when(some),
                entry("Rétablir", Act::Undo(true)).when(some),
                line(entry("Couper", Act::Cut).when(selected)),
                entry("Copier", Act::Copy).when(selected),
                entry("Coller", Act::Paste).when(some),
                line(entry("Tout sélectionner", Act::SelectAll).when(some)),
                text("Dupliquer la sélection", Gesture::DuplicateSelection),
                text("Dupliquer les lignes", Gesture::DuplicateLines),
                Entry { checked: self.script.ui.wrap, ..entry("Retour à la ligne automatique", Act::Wrap) },
                line(more("Ligne", Menu::Line).when(some)),
                more("Repli", Menu::Folding).when(some),
                line(text("Retirer les espaces en fin de ligne", Gesture::TrimSpaces)),
                text("Retirer les lignes vides à la fin", Gesture::TrimEnd),
                more("Indentation", Menu::Indentation).when(some),
                line(more("Changer la casse", Menu::Case).when(selected)),
                ];
                if !shaders {
                    let place = entries.iter().position(|entry| entry.line && entry.label.starts_with("Retirer")).unwrap_or(entries.len());
                    entries[place].line = false;
                    entries.insert(place, line(entry("Proposer des noms", Act::Complete).when(some)));
                }
                entries
            }
            Menu::Line => vec![
                text("Monter", Gesture::MoveUp),
                text("Descendre", Gesture::MoveDown),
                text("Indenter", Gesture::Indent),
                text("Désindenter", Gesture::Unindent),
                text("Supprimer la ligne", Gesture::DeleteLines),
                text("Joindre les lignes", Gesture::JoinLines),
                entry("Commenter ou décommenter", Act::Comment),
            ],
            Menu::Folding => {
                let mut entries = vec![entry("Replier ou déplier la ligne", Act::Fold), entry("Replier toutes les lignes", Act::FoldAll(true)), entry("Déplier toutes les lignes", Act::FoldAll(false))];
                if !shaders {
                    entries.push(text("Créer une région de code", Gesture::Region).when(selected));
                }
                entries
            }
            Menu::Indentation => vec![text("Convertir en espaces", Gesture::ToSpaces), text("Convertir en tabulations", Gesture::ToTabs)],
            Menu::Case => vec![text("Majuscules", Gesture::Uppercase), text("Minuscules", Gesture::Lowercase), text("Majuscule à chaque mot", Gesture::Capitalize)],
            Menu::Search => {
                let mut entries = vec![
                entry("Rechercher…", Act::Find).when(some),
                entry("Suivant", Act::FindStep(true)).when(some),
                entry("Précédent", Act::FindStep(false)).when(some),
                entry("Remplacer…", Act::Replace).when(some),
                line(entry("Rechercher dans les fichiers…", Act::FindFiles(false))),
                entry("Remplacer dans les fichiers…", Act::FindFiles(true)),
                ];
                if !shaders {
                    entries.push(line(entry("Aide sur le mot", Act::Help).when(some)));
                }
                entries
            }
            Menu::Goto if shaders => vec![entry("Atteindre la ligne…", Act::Line).when(some), line(more("Signets", Menu::Bookmarks).when(some))],
            Menu::Goto => vec![
                entry("Atteindre la fonction…", Act::Function).when(some),
                entry("Atteindre la ligne…", Act::Line).when(some),
                entry("Atteindre la définition", Act::Definition).when(some),
                line(more("Signets", Menu::Bookmarks).when(some)),
                more("Points d’arrêt", Menu::Breakpoints).when(some),
            ],
            Menu::Breakpoints => {
                let any = open.is_some_and(|open| !self.debugger.breakpoints.of(&open.resource).is_empty());
                vec![
                    entry("Ajouter ou retirer un point d’arrêt", Act::Run(Command::ToggleBreakpoint)),
                    entry("Retirer tous les points d’arrêt", Act::ClearBreakpoints).when(self.debugger.breakpoints.all().next().is_some()),
                    entry("Point d’arrêt suivant", Act::BreakpointStep(true)).when(any),
                    entry("Point d’arrêt précédent", Act::BreakpointStep(false)).when(any),
                ]
            }
            Menu::Debug => {
                let run = |label: &str, command: Command| Entry { keys: self.shortcut_text(command), ..Entry::new(label, Act::Run(command)) }.when(self.can_run(command));
                vec![
                    run("Pas à pas entrant", Command::DebugStepInto),
                    run("Pas à pas principal", Command::DebugStepOver),
                    run("Pas à pas sortant", Command::DebugStepOut),
                    line(run("Interrompre", Command::DebugPause)),
                    run("Continuer", Command::DebugContinue),
                ]
            }
            Menu::Bookmarks => {
                let any = open.is_some_and(|open| !open.bookmarks.is_empty());
                vec![
                    entry("Ajouter ou retirer un signet", Act::Bookmark),
                    entry("Retirer tous les signets", Act::ClearBookmarks).when(any),
                    entry("Signet suivant", Act::BookmarkStep(true)).when(any),
                    entry("Signet précédent", Act::BookmarkStep(false)).when(any),
                ]
            }
            Menu::Zoom => ZOOMS.iter().rev().map(|&zoom| Entry { checked: zoom == self.script.ui.zoom, ..Entry::new(&format!("{zoom} %"), Act::Zoom(zoom)) }).collect(),
            Menu::Document(index) => {
                let count = self.script.scripts().count();
                let Some(open) = self.script.scripts().nth(index) else { return Vec::new() };
                let uid = std::fs::read_to_string(open.path.with_added_extension("uid")).ok().map(|uid| uid.trim().to_owned());
                vec![
                    entry("Enregistrer", Act::Save).when(index == self.script.place),
                    entry("Fermer", Act::CloseOne(index)),
                    entry("Fermer les autres", Act::CloseOthers(index)).when(count > 1),
                    entry("Fermer ceux du dessous", Act::CloseBelow(index)).when(index + 1 < count),
                    entry("Fermer tout", Act::CloseAll),
                    line(entry("Copier le chemin", Act::CopyPath(index))),
                    entry("Copier l’UID", Act::CopyUid(uid.clone().unwrap_or_default())).when(uid.is_some()),
                    entry("Montrer dans Fichiers", Act::ShowInFiles(index)),
                    line(entry("Monter", Act::Move(index, false)).when(index > 0)),
                    entry("Descendre", Act::Move(index, true)).when(index + 1 < count),
                    entry("Trier", Act::Sort).when(count > 1),
                ]
            }
        }
    }

    /// A control that opens a menu under itself, or closes it.
    fn code_opener(&self, control: Div, shaders: bool, id: &str, menu: Menu, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = self.script.ui_of(shaders).menu.is_some_and(|(shown, _)| shown == menu);
        let palette = theme::get();
        control
            .id(format!("{}-{id}", tag(shaders)))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .rounded(px(4.))
            .cursor_pointer()
            .when(open, |control| control.bg(rgb(palette.selected)))
            .hover(|style| style.bg(rgb(palette.hover)))
            .children(self.point_of(format!("{}:{id}", tag(shaders)), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.script.ui.menu = (!open).then_some((menu, event.position + point(px(-20.), px(16.))));
                    cx.notify();
                }),
            )
    }

    fn code_bar(&self, shaders: bool, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let ui = self.script.ui_of(shaders);
        let tag = tag(shaders);
        let width = f32::from(ui.pane.size.width);
        // The scripts have one more menu. Their arrows are the last to go.
        let narrow = width < if shaders { NARROW } else { NARROW + 100. };
        let arrows = !narrow || width > NARROW - 30.;
        let separator = || div().flex_none().w(px(2.)).h(theme::tall(20.)).mx(px(4.)).bg(rgb(palette.window));
        let menu = |name: &'static str, menu: Menu, cx: &mut Context<Self>| self.code_opener(div().h(theme::tall(28.)).px(px(if narrow { 5. } else { 8. })), shaders, name, menu, cx).child(name);
        let arrow = |forward: bool, cx: &mut Context<Self>| {
            let id = if forward { "forward" } else { "back" };
            theme::icon_action(if forward { "Forward" } else { "Back" }, !if forward { &ui.forward } else { &ui.back }.is_empty())
                .id(format!("{tag}-{id}"))
                .relative()
                .children(self.point_of(format!("{tag}:{id}"), cx))
                .tooltip(theme::hint(if forward { "Document suivant" } else { "Document précédent" }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.go_through(forward, cx);
                        cx.notify();
                    }),
                )
        };
        let link = |id: &'static str, icon: &str, label: &'static str, hint: &'static str, from: f32, page: String, cx: &mut Context<Self>| {
            div()
                .id(format!("{tag}-{id}"))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .h(theme::tall(28.))
                .px(px(8.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette.hover)))
                .tooltip(theme::hint(hint))
                .child(theme::icon(icon, palette.text))
                .children((width > from).then_some(label))
                .relative()
                .children(self.point_of(format!("{tag}:{id}"), cx))
                .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, _, cx| cx.open_url(&page)))
        };
        let mut menus = vec![menu("Fichier", Menu::File, cx), menu("Édition", Menu::Edit, cx), menu("Rechercher", Menu::Search, cx), menu("Atteindre", Menu::Goto, cx)];
        if !shaders {
            menus.push(menu("Débogage", Menu::Debug, cx));
        }
        let menus = menus.into_iter().map(IntoElement::into_any_element).collect();
        let shown = self.script.shown_of(shaders);
        let name = shown.map(|open| open.path.file_name().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_default();
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(40.))
            .px(px(4.))
            .child(
                div()
                    .id(format!("{tag}-list"))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(theme::tall(28.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .child(theme::icon("SidebarLeft", if ui.listed { palette.accent_text } else { palette.text }))
                    .hover(|style| style.bg(rgb(palette.hover)))
                    .tooltip(theme::hint("Afficher ou cacher la liste des fichiers"))
                    .children(self.point_of(format!("{tag}:list"), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.script.ui.listed = !this.script.ui.listed;
                            cx.notify();
                        }),
                    ),
            )
            .child(separator())
            .child(self.strip(format!("{tag}-menus"), None, (0., 4.), menus, cx))
            .child(div().flex_1().min_w_0().px_2().truncate().text_center().children((!narrow).then_some(name)))
            .children((!narrow).then(|| {
                let page = format!("{DOCUMENTATION}{}", if shaders { SHADERS } else { "/index.html" });
                link("docs", "ExternalLink", "Documentation en ligne", "Ouvrir la documentation de Godot", if shaders { 700. } else { 900. }, page, cx)
            }))
            .children((!narrow && !shaders).then(|| link("help", "HelpSearch", "Rechercher dans l’aide", "Ouvrir la référence des classes de Godot", 900., format!("{DOCUMENTATION}/classes/index.html"), cx)))
            .children(arrows.then(separator))
            .children(arrows.then(|| arrow(false, cx)))
            .children(arrows.then(|| arrow(true, cx)))
    }

    /// The open files, with a filter over them.
    fn code_list(&self, shaders: bool, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let filter = self.filter_text(InputTarget::CodeFilter(shaders), &self.script.ui_of(shaders).filter).trim().to_lowercase();
        let (scripts, place) = self.script.list_of(shaders);
        let (tag, accent) = (tag(shaders), palette.accent);
        let names: Vec<_> = scripts.iter().map(|open| open.path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
        let rows: Vec<_> = scripts
            .iter()
            .enumerate()
            .filter(|(index, _)| names[*index].to_lowercase().contains(&filter))
            .map(|(index, open)| {
                let shown = index == place;
                // Two files with one name say their folder.
                let twice = names.iter().filter(|name| **name == names[index]).count() > 1;
                let folder = open.path.parent().and_then(Path::file_name).filter(|_| twice);
                let name = folder.map_or_else(|| names[index].clone(), |folder| format!("{}/{}", folder.to_string_lossy(), names[index]));
                let mark = if open.buffer.dirty() { "(*)" } else { "" };
                div()
                    .id(format!("{tag}-file-{index}"))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .h(theme::tall(23.))
                    .px(px(4.))
                    .rounded(px(3.))
                    .cursor_pointer()
                    .when(shown, |row| row.bg(rgb(palette.selected)).text_color(rgb(palette.accent_text)))
                    .when(!shown, |row| row.hover(|style| style.bg(rgb(palette.hover))))
                    .tooltip(theme::hint(open.resource.clone()))
                    .children(self.point_of(format!("{tag}:file:{}", names[index]), cx))
                    .children(crate::icons::path(if shaders { "Shader" } else { "GDScript" }).map(|path| crate::icons::picture(&path, 16.)))
                    .child(div().flex_1().min_w_0().truncate().child(format!("{name}{mark}")))
                    .drag_over::<FileDrag>(move |row, drag, _, _| if drag.0 < index { row.border_b_2().border_color(rgb(accent)) } else { row.border_t_2().border_color(rgb(accent)) })
                    .on_drop(cx.listener(move |this, drag: &FileDrag, _, cx| {
                        let from = drag.0;
                        this.script.arrange(|all| {
                            if from < all.len() {
                                let open = all.remove(from);
                                all.insert(index.min(all.len()), open);
                            }
                        });
                        this.remember_tabs();
                        cx.notify();
                    }))
                    .on_drag(FileDrag(index), move |_, _, _, cx| cx.new(|_| DragLabel(name.clone().into())))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.script.show(index);
                            this.script.editing = true;
                            this.remember_tabs();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.script.show(index);
                            this.script.ui.menu = Some((Menu::Document(index), event.position));
                            cx.notify();
                        }),
                    )
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST).min(self.script.ui_of(shaders).pane.size.width * 0.35))
            .h_full()
            .gap(px(4.))
            .child(div().flex().flex_none().child(self.filter_field(InputTarget::CodeFilter(shaders), &self.script.ui_of(shaders).filter, "Filtrer les documents", cx)))
            .child(div().id(format!("{tag}-files")).flex_1().min_h_0().overflow_y_scroll().flex().flex_col().p(px(5.)).rounded(px(4.)).bg(rgb(palette.field)).children(rows))
            .children((!shaders).then(|| self.method_list(cx)))
    }

    /// The functions of the script shown, as Godot lists them under the files.
    fn method_list(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let ui = self.script.ui_of(false);
        let filter = self.filter_text(InputTarget::MethodFilter, &ui.methods).trim().to_lowercase();
        let mut functions = self.script.shown_of(false).filter(|open| open.is_script()).map(|open| navigate::functions(open.buffer.lines())).unwrap_or_default();
        functions.retain(|function| function.name.to_lowercase().contains(&filter));
        if ui.sorted {
            functions.sort_by_key(|function| function.name.to_lowercase());
        }
        let rows = functions.into_iter().enumerate().map(|(index, function)| {
            div()
                .id(("method", index))
                .relative()
                .flex_none()
                .h(theme::tall(24.))
                .px(px(4.))
                .rounded(px(3.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette.hover)))
                .truncate()
                .children(self.point_of(format!("method:{}", function.name), cx))
                .child(function.name.clone())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.choose_function(function.clone());
                        cx.notify();
                    }),
                )
        }).collect::<Vec<_>>();
        let sort = theme::icon_control("Sort", ui.sorted)
            .id("method-sort")
            .relative()
            .children(self.point_of("method:sort".into(), cx))
            .tooltip(theme::hint("Trier les méthodes par nom"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let ui = this.script.ui_mut(false);
                    ui.sorted = !ui.sorted;
                    cx.notify();
                }),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(4.))
            .child(div().flex().flex_none().items_center().gap(px(4.)).child(self.filter_field(InputTarget::MethodFilter, &ui.methods, "Filtrer les méthodes", cx)).child(sort))
            .child(div().id("methods").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().p(px(5.)).rounded(px(4.)).bg(rgb(palette.field)).font_family(super::FONT).text_size(theme::text(13.)).children(rows))
    }

    /// The whole text in small, at its right; a click or a drag scrolls to a line.
    fn code_map(&self, open: &OpenScript, shaders: bool, cx: &mut Context<Self>) -> Option<Div> {
        let state = open.component.as_ref()?.state.clone();
        let lines = self.script.ui_of(shaders).map_of(open);
        let entity = cx.entity();
        let (moving, released) = (entity.clone(), entity.clone());
        // Where the text is: its first line shown, and how many are.
        let place = {
            let state = state.clone();
            move |cx: &App| {
                let state = state.read(cx);
                let height = f64::from(f32::from(state.line_height().unwrap_or(px(super::LINE))));
                (-state.scroll_y_f64() / height, f64::from(f32::from(state.input_bounds().size.height)) / height)
            }
        };
        let map = canvas(
            move |bounds, _, cx| {
                entity.update(cx, |this, _| this.script.ui_mut(shaders).map_bounds = bounds);
                place(cx)
            },
            move |bounds: Bounds<Pixels>, (top, visible), window, _| {
                let rows = (f32::from(bounds.size.height) / MAP_LINE) as usize;
                let start = map_start(lines.len(), rows, top, visible);
                let y = |line: f64| bounds.top() + px(((line - start) * f64::from(MAP_LINE)) as f32);
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    window.paint_quad(fill(Bounds::new(point(bounds.left(), y(top)), size(bounds.size.width, px(visible.min(lines.len() as f64) as f32 * MAP_LINE))), rgba(0xffffff1a)));
                    for (row, line) in lines.iter().enumerate().skip(start as usize).take(rows + 1) {
                        for &(from, to, color) in line {
                            let left = bounds.left() + px(from as f32 * MAP_CHARACTER.0);
                            if left >= bounds.right() {
                                break;
                            }
                            // Half as bright: the letters do not fill their place.
                            let color = color & 0xffffff00 | 0x99;
                            window.paint_quad(fill(Bounds::new(point(left, y(row as f64)), size(px((to - from) as f32 * MAP_CHARACTER.0), px(MAP_CHARACTER.1))), rgba(color)));
                        }
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                        moving.update(cx, |this, cx| {
                            if this.script.ui.map_held {
                                this.scroll_by_map(event.position, cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| released.update(cx, |this, _| this.script.ui_mut(shaders).map_held = false));
            },
        );
        Some(
            div()
                .flex_none()
                .w(px(MAP))
                .h_full()
                .py(px(4.))
                .cursor_default()
                .relative()
                .children(self.point_of(format!("{}:map", tag(shaders)), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.script.editing = true;
                        this.script.ui.map_held = true;
                        this.scroll_by_map(event.position, cx);
                    }),
                )
                .child(map.size_full()),
        )
    }

    /// Puts the line under the pointer in the middle of the text.
    fn scroll_by_map(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(open) = self.script.open.as_ref() else { return };
        let Some(component) = open.component.as_ref() else { return };
        let (count, bounds) = (open.buffer.lines().len(), self.script.ui.map_bounds);
        component.state.update(cx, |state, cx| {
            let height = f64::from(f32::from(state.line_height().unwrap_or(px(super::LINE))));
            let visible = f64::from(f32::from(state.input_bounds().size.height)) / height;
            let rows = (f32::from(bounds.size.height) / MAP_LINE) as usize;
            let start = map_start(count, rows, -state.scroll_y_f64() / height, visible);
            let line = f64::from(f32::from(at.y - bounds.top()) / MAP_LINE) + start;
            let top = (line - visible / 2.).clamp(0., (count as f64 - visible).max(0.));
            state.set_scroll_y_f64(-top * height, cx);
        });
        cx.notify();
    }

    /// Under the text: its error, then the zoom, the cursor's place and the indentation.
    fn code_status(&self, open: &OpenScript, shaders: bool, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let separator = || div().flex_none().w(px(2.)).h(theme::tall(20.)).bg(rgb(palette.window));
        let ui = self.script.ui_of(shaders);
        let tag = tag(shaders);
        // A click lists them under the text.
        let count = |severity: Severity, icon: &str, id: &str, cx: &mut Context<Self>| {
            let count = open.diagnostics.iter().filter(|diagnostic| diagnostic.severity == severity).count();
            let listed = ui.problems == Some(severity);
            (count > 0).then(|| {
                div()
                    .id(format!("{tag}-{id}"))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .h(theme::tall(24.))
                    .px(px(6.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(listed, |button| button.bg(rgb(palette.selected)))
                    .hover(|style| style.bg(rgb(palette.hover)))
                    .text_color(rgba(severity.color()))
                    .children(self.point_of(format!("{tag}:{id}"), cx))
                    .child(theme::icon(icon, severity.color() >> 8))
                    .child(count.to_string())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.script.ui.problems = (!listed).then_some(severity);
                            cx.notify();
                        }),
                    )
            })
        };
        let errors = count(Severity::Error, "StatusError", "errors", cx);
        let warnings = count(Severity::Warning, "NodeWarning", "warnings", cx);
        let cursor = open.buffer.cursor;
        let place = format!("{:>4} : {:>3}", cursor.line + 1, column(open.buffer.line(cursor.line), cursor.col));
        let cell = || div().h(theme::tall(24.)).px(px(6.)).whitespace_nowrap();
        let mut entries: Vec<_> = errors.into_iter().chain(warnings).map(IntoElement::into_any_element).collect();
        entries.push(separator().into_any_element());
        entries.extend([
            self.code_opener(cell(), shaders, "zoom", Menu::Zoom, cx).font_family(super::FONT).text_size(theme::text(13.)).child(format!("{} %", ui.zoom)).into_any_element(),
            separator().into_any_element(),
            cell()
                    .id(format!("{tag}-place"))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(palette.hover)))
                    .font_family(super::FONT)
                    .text_size(theme::text(13.))
                    .tooltip(theme::hint("Numéros de ligne et de colonne"))
                    .children(self.point_of(format!("{tag}:place"), cx))
                    .child(place)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_goto_line();
                            cx.notify();
                        }),
                    ).into_any_element(),
            separator().into_any_element(),
            self.code_opener(cell(), shaders, "indentation", Menu::Indentation, cx)
                    .font_family(super::FONT)
                    .text_size(theme::text(13.))
                    .child(if open.buffer.spaces() { "Espaces" } else { "Tabulations" }).into_any_element(),
        ]);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(theme::tall(32.))
            .gap(px(6.))
            .px(px(6.))
            .child(self.script_diagnostic(open, cx))
            .child(self.strip(format!("{tag}-status"), None, (6., 5.), entries, cx))
    }

    /// The errors or the warnings, under the text. A click goes to one.
    fn problem_list(&self, open: &OpenScript, shaders: bool, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let severity = self.script.ui_of(shaders).problems?;
        let palette = theme::get();
        let rows: Vec<_> = open
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == severity)
            .enumerate()
            .map(|(index, diagnostic)| {
                let (line, column) = (diagnostic.line, diagnostic.column);
                div()
                    .id(("problem", index))
                    .relative()
                    .flex()
                    .flex_none()
                    .gap(px(10.))
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(3.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(palette.hover)))
                    .children(self.point_of(format!("{}:problem:{}", tag(shaders), line + 1), cx))
                    .child(div().flex_none().w(px(70.)).text_color(rgba(severity.color())).child(format!("Ligne {}", line + 1)))
                    .child(div().flex_1().min_w_0().child(diagnostic.message.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.go_to_diagnostic(line, column);
                            cx.notify();
                        }),
                    )
            })
            .collect();
        (!rows.is_empty()).then(|| div().id(format!("{}-problems", tag(shaders))).flex_none().max_h(px(120.)).mt(px(4.)).overflow_y_scroll().flex().flex_col().p(px(4.)).rounded(px(4.)).bg(rgb(palette.field)).text_size(theme::text(13.)).children(rows))
    }

    pub(super) fn godot_code_panel(&self, shaders: bool, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let held = self.script.shaders == shaders;
        let ui = self.script.ui_of(shaders);
        let narrow = ui.pane.size.width < px(NARROW);
        let open = self.script.shown_of(shaders);
        let text = div().flex().flex_1().min_h_0().w_full().overflow_hidden().rounded(px(4.)).bg(rgb(crate::theme::get().code));
        let text = match open {
            Some(open) => {
                let area = open.component.as_ref().map(|component| self.code_area(open, component, shaders, cx));
                text.children(area.map(|area| area.min_w_0())).children((!narrow).then(|| self.code_map(open, shaders, cx)).flatten())
            }
            None => text.p_3().text_size(theme::text(13.)).text_color(rgb(palette.muted)).child(div().flex_1().min_w_0().child(if shaders {
                "Double-cliquez sur un shader dans Fichiers, ou choisissez Nouveau shader… dans le menu Fichier."
            } else {
                "Double-cliquez sur un script dans Fichiers, ou choisissez Ouvrir le script sur un nœud."
            })),
        };
        let editor = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(text)
            .children(open.and_then(|open| self.problem_list(open, shaders, cx)))
            .children(if held { self.script_prompt_bar(cx) } else { None })
            .children(open.map(|open| self.code_status(open, shaders, cx)));
        let entity = cx.entity();
        let menu = ui.menu.filter(|_| held).map(|(menu, at)| self.popup(tag(shaders), at, ui.pane, self.code_entries(menu), Self::code_act, |menu| menu, cx));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.panel))
            .text_size(theme::text(14.))
            .child(canvas(move |bounds, _, cx| entity.update(cx, |this, _| this.script.ui_mut(shaders).pane = bounds), |_, _, _, _| {}).absolute().inset_0())
            .child(self.code_bar(shaders, cx))
            .child(div().flex().flex_1().min_h_0().gap(px(4.)).px(px(4.)).children(ui.listed.then(|| self.code_list(shaders, cx))).child(editor))
            .children(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_godots_and_each_has_one_use() {
        for shaders in [false, true] {
            for (index, (key, act)) in keys(shaders).enumerate() {
                assert!(Keystroke::parse(key).is_ok(), "{key}");
                assert!(keys(shaders).take(index).all(|(other, done)| other != key && done != act), "{key} twice");
                let elsewhere = shortcuts::code_elsewhere(key);
                assert!(keys(shaders).take(index).all(|(other, _)| shortcuts::code_elsewhere(other) != elsewhere), "{elsewhere} twice outside macOS");
            }
        }
    }

    /// As Godot 4.8 lists them on Windows, in `script_editor` and `script_text_editor`.
    #[test]
    fn outside_macos_the_keys_are_those_of_godot() {
        for (name, key, act) in [
            ("new_script", "ctrl-n", Act::New(false)),
            ("reopen_closed_script", "ctrl-shift-t", Act::Reopen),
            ("save", "ctrl-alt-s", Act::Save),
            ("save_all", "alt-shift-s", Act::SaveAll),
            ("close_file", "ctrl-w", Act::Close),
            ("duplicate_selection", "ctrl-shift-d", Act::Text(Gesture::DuplicateSelection)),
            ("duplicate_lines", "ctrl-alt-down", Act::Text(Gesture::DuplicateLines)),
            ("toggle_word_wrap", "alt-z", Act::Wrap),
            ("move_up", "alt-up", Act::Text(Gesture::MoveUp)),
            ("move_down", "alt-down", Act::Text(Gesture::MoveDown)),
            ("unindent", "shift-tab", Act::Text(Gesture::Unindent)),
            ("delete_line", "ctrl-shift-k", Act::Text(Gesture::DeleteLines)),
            ("join_lines", "ctrl-shift-j", Act::Text(Gesture::JoinLines)),
            ("toggle_comment", "ctrl-k", Act::Comment),
            ("toggle_fold_line", "alt-f", Act::Fold),
            ("trim_trailing_whitespace", "ctrl-alt-t", Act::Text(Gesture::TrimSpaces)),
            ("convert_indent_to_spaces", "ctrl-shift-y", Act::Text(Gesture::ToSpaces)),
            ("convert_indent_to_tabs", "ctrl-shift-i", Act::Text(Gesture::ToTabs)),
            ("find", "ctrl-f", Act::Find),
            ("find_next", "f3", Act::FindStep(true)),
            ("find_previous", "shift-f3", Act::FindStep(false)),
            ("replace", "ctrl-r", Act::Replace),
            ("goto_line", "ctrl-g", Act::Line),
            ("toggle_bookmark", "ctrl-alt-b", Act::Bookmark),
            ("goto_next_bookmark", "ctrl-b", Act::BookmarkStep(true)),
            ("convert_to_uppercase", "shift-f4", Act::Text(Gesture::Uppercase)),
            ("convert_to_lowercase", "shift-f5", Act::Text(Gesture::Lowercase)),
            ("capitalize", "shift-f6", Act::Text(Gesture::Capitalize)),
            ("create_code_region", "alt-r", Act::Text(Gesture::Region)),
            ("goto_function", "ctrl-alt-f", Act::Function),
            ("remove_all_breakpoints", "ctrl-shift-f9", Act::ClearBreakpoints),
            ("goto_next_breakpoint", "ctrl-.", Act::BreakpointStep(true)),
            ("goto_previous_breakpoint", "ctrl-,", Act::BreakpointStep(false)),
            ("contextual_help", "alt-f1", Act::Help),
        ] {
            let (here, _) = keys(false).find(|(_, other)| *other == act).unwrap();
            assert_eq!(shortcuts::code_elsewhere(here), key, "{name}");
        }
    }

    #[test]
    fn blocks_fold_from_brace_to_brace() {
        let text = "void a() {\n\tb;\n\tif (c) {\n\t\td;\n\t}\n}\n// {\n/* {\n} */\nvoid e() {}\nvoid f() {\n}";
        assert_eq!(blocks(text), [(0, 5), (2, 4)]);
        assert_eq!(blocks("}\n{\n"), []);
    }

    #[test]
    fn scripts_fold_by_their_depth() {
        let text = "class_name A\n\nfunc a():\n\tif b:\n\t\tc\n\n\td\n\n\n# Un\n# Deux\nfunc e(): pass\n#region F\nvar g\n#endregion\nfunc h():\n\ti";
        assert_eq!(script_blocks(text), [(2, 7), (3, 5), (9, 11), (12, 15), (15, 17)]);
        assert_eq!(script_blocks("a\nb\n"), []);
    }

    #[test]
    fn the_map_has_the_words_of_the_text() {
        let lines = map_lines(&["\tfoo  bar".to_owned(), String::new()], Language::Shader);
        assert_eq!(lines[0].iter().map(|(from, to, _)| (*from, *to)).collect::<Vec<_>>(), [(4, 7), (9, 12)]);
        assert!(lines[1].is_empty());
        assert_eq!(map_start(100, 200, 50., 10.), 0., "a short text does not move");
        assert_eq!(map_start(300, 100, 290., 10.), 200., "the end of a long one is at its end");
        assert_eq!(column("\ta", 1), 5);
    }

    #[test]
    fn the_help_is_asked_with_a_name_only() {
        assert!(help_page("move_and_slide").ends_with("/search.html?q=move_and_slide"));
        for text in ["", "\"secret\"", "a b", "é"] {
            assert!(help_page(text).ends_with("/classes/index.html"), "{text}");
        }
    }

    #[test]
    fn the_places_left_are_kept_for_the_arrows() {
        let mut ui = CodeUi::default();
        for (name, line) in [("a", 0), ("a", 4), ("b", 0), ("c", 1)] {
            ui.follow(Some((Path::new(name), Pos::new(line, 0))));
        }
        assert_eq!(ui.back, [(PathBuf::from("a"), Pos::new(4, 0)), (PathBuf::from("b"), Pos::new(0, 0))]);
        assert_eq!(ui.recent, ["c", "b", "a"].map(PathBuf::from));
        ui.leave((PathBuf::from("b"), Pos::new(0, 0)));
        assert_eq!(ui.back.len(), 2, "a place is not left twice");
    }

    #[test]
    fn files_change_places_around_the_one_shown() {
        let mut editor = ScriptEditor::default();
        let root = Path::new("/game");
        for name in ["c", "a", "b"] {
            editor.add(OpenScript::new(root.join(name), root, String::new()));
        }
        editor.show(1);
        editor.arrange(|all| all.sort_by_key(|open| open.path.clone()));
        assert_eq!((editor.place, editor.open.as_ref().unwrap().path.as_path()), (0, root.join("a").as_path()));
        editor.arrange(|all| all.swap(0, 1));
        assert_eq!(editor.scripts().map(|open| open.resource.as_str()).collect::<Vec<_>>(), ["res://b", "res://a", "res://c"]);
    }
}
