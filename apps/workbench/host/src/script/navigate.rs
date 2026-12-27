//! Finding in the Script panel, as in Godot's script editor: the find and
//! replace bar (⌘F, ⌥⌘F), Go to line (⌘L), Go to function (⌃⌘J), and Go
//! to definition (⌘-click), with GDSuite's gdanalyzer; ⌃⌘← goes back.

use super::buffer::Pos;
use super::{OpenScript, typed_text};
use crate::{Workbench, theme};
use gpui::{Context, Div, Keystroke, ScrollStrategy, div, prelude::*, px, rgb};
use std::path::Path;

/// The functions the Go to function list shows at most.
const LISTED: usize = 8;

/// Godot's colors for search results, read from its settings.
pub const RESULT: u32 = 0xffffff12;
pub const RESULT_BORDER: u32 = 0x699ce861;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Query,
    Replace,
}

pub struct FindBar {
    pub query: String,
    /// The replacement, when the bar replaces.
    pub replace: Option<String>,
    pub field: Field,
    /// Match case.
    pub case: bool,
}

pub enum Prompt {
    Find(FindBar),
    /// Go to line, with the typed number.
    Line(String),
    /// Go to function: the filter, and the chosen entry.
    Function { query: String, selected: usize },
}

/// A function of a script: its name, its line and the byte of its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub line: usize,
    pub col: usize,
}

/// The functions declared in `lines`, inner classes' included, in order.
pub fn functions(lines: &[String]) -> Vec<Function> {
    lines
        .iter()
        .enumerate()
        .filter_map(|(line, text)| {
            let code = text.trim_start();
            let rest = code.strip_prefix("static ").unwrap_or(code).strip_prefix("func ")?;
            let name: String = rest.trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let col = text.len() - rest.trim_start().len();
            (!name.is_empty()).then_some(Function { name, line, col })
        })
        .collect()
}

/// The functions whose name holds `query`, in any case; those that start with it first.
pub fn matching_functions(lines: &[String], query: &str) -> Vec<Function> {
    let query = query.to_lowercase();
    let mut found: Vec<Function> = functions(lines).into_iter().filter(|f| f.name.to_lowercase().contains(&query)).collect();
    found.sort_by_key(|f| !f.name.to_lowercase().starts_with(&query));
    found
}

/// The byte offset of `pos` in `lines` joined with line breaks.
fn offset(lines: &[String], pos: Pos) -> usize {
    lines[..pos.line].iter().map(|line| line.len() + 1).sum::<usize>() + pos.col
}

/// The line and byte in the line of a byte `offset` of `text`.
fn position(text: &str, offset: usize) -> Pos {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count();
    Pos::new(line, before.len() - before.rfind('\n').map_or(0, |at| at + 1))
}

/// The identifier around `col` of `line`.
pub(super) fn word_at(line: &str, col: usize) -> &str {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let start = line[..col].trim_end_matches(is_word).len();
    let end = line[col..].find(|c: char| !is_word(c)).map_or(line.len(), |at| col + at);
    &line[start..end]
}

/// Where the name at `offset` of `text`, the script `resource` as it is
/// in the editor, is declared: its script and the position there, from
/// GDSuite (`gdanalyzer::navigation::definition`).
fn definition(project: &gdanalyzer::project::Project, resource: &str, text: &str, offset: usize, name: &str) -> Result<(String, Pos), String> {
    let found = gdanalyzer::navigation::definition(project, resource, text, offset)
        .ok_or_else(|| format!("« {name} » n’a pas de définition dans le projet."))?;
    let source = if found.path == resource { Some(text.to_owned()) } else { project.source(&found.path) };
    let pos = source.map_or(Pos::default(), |source| position(&source, found.range.start));
    Ok((found.path, pos))
}

impl Workbench {
    /// Puts the cursor at `pos` of the script `resource`, opening it if
    /// needed, and remembers where it was for Revenir.
    fn jump(&mut self, resource: &str, pos: Pos, cx: &mut Context<Self>) {
        let Some(open) = self.script.open.as_ref() else { return };
        let from = (open.path.clone(), open.buffer.cursor);
        if open.resource != resource {
            let file = resource.strip_prefix("res://").map(|relative| self.files.absolute(Path::new(relative)));
            let Some(Ok(file)) = file else {
                self.status = format!("Script introuvable : {resource}");
                return;
            };
            self.open_script(&file, cx);
            if self.script.open.as_ref().is_none_or(|open| open.resource != resource) {
                return;
            }
        }
        self.script.ui.leave(from);
        self.place_cursor(pos);
    }

    /// Where the cursor was before a jump, for Revenir.
    pub(crate) fn remember_place(&mut self, from: Option<(std::path::PathBuf, Pos)>) {
        if let Some(from) = from {
            self.script.ui.leave(from);
        }
    }

    pub(crate) fn place_cursor(&mut self, pos: Pos) {
        if let Some(open) = self.script.open.as_mut() {
            open.buffer.set_cursor(pos, false);
            let line = open.buffer.cursor.line;
            self.script.scroll.scroll_to_item(line, ScrollStrategy::Center);
            self.script.editing = true;
        }
    }

    /// Goes to where the name under the cursor is declared, maybe in another script.
    pub(crate) fn go_to_definition(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.script.open.as_ref() else {
            self.status = "Ouvrez un script d’abord.".into();
            return;
        };
        if !open.is_script() {
            self.status = "Aller à la définition ne concerne que les scripts GDScript.".into();
            return;
        }
        let cursor = open.buffer.cursor;
        let name = word_at(open.buffer.line(cursor.line), cursor.col).to_owned();
        if name.is_empty() {
            self.status = "Placez le curseur sur un nom.".into();
            return;
        }
        let (resource, text, at) = (open.resource.clone(), open.buffer.text_lf(), offset(open.buffer.lines(), cursor));
        let found = {
            let name = name.clone();
            self.script_worker().ask(move |known| definition(known.project(), &resource, &text, at, &name))
        };
        match futures::executor::block_on(found).unwrap_or_else(|_| Err(format!("La définition de « {name} » n’a pas pu être cherchée."))) {
            Ok((script, pos)) => {
                self.jump(&script, pos, cx);
                self.status = format!("Définition de « {name} ».");
            }
            Err(error) => self.status = error,
        }
    }

    /// Back to where the cursor was before the last jump.
    pub(crate) fn go_back(&mut self, cx: &mut Context<Self>) {
        self.go_through(false, cx);
    }

    /// To the place left before, or to the one come back from.
    pub(super) fn go_through(&mut self, forward: bool, cx: &mut Context<Self>) {
        let ui = &mut self.script.ui;
        let Some((path, pos)) = (if forward { ui.forward.pop() } else { ui.back.pop() }) else {
            self.status = if forward { "Rien après." } else { "Rien avant." }.into();
            return;
        };
        if let Some(open) = &self.script.open {
            let here = (open.path.clone(), open.buffer.cursor);
            if forward { ui.back.push(here) } else { ui.forward.push(here) }
        }
        ui.last = Some((path.clone(), pos));
        if self.script.open.as_ref().is_none_or(|open| open.path != path) {
            self.open_script(&path, cx);
        }
        if self.script.open.as_ref().is_some_and(|open| open.path == path) {
            self.place_cursor(pos);
        }
    }

    pub(crate) fn open_goto_function(&mut self) {
        if self.prompt_ready() {
            self.script.prompt = Some(Prompt::Function { query: String::new(), selected: 0 });
        }
    }

    fn function_choices(&self) -> Vec<Function> {
        match (&self.script.open, &self.script.prompt) {
            (Some(open), Some(Prompt::Function { query, .. })) => matching_functions(open.buffer.lines(), query),
            _ => Vec::new(),
        }
    }

    pub(super) fn choose_function(&mut self, function: Function) {
        self.script.prompt_active = false;
        self.script.prompt = None;
        let Some(open) = self.script.open.as_ref() else { return };
        let from = (open.path.clone(), open.buffer.cursor);
        self.script.ui.leave(from);
        self.place_cursor(Pos::new(function.line, function.col));
    }
}


impl Workbench {
    fn prompt_ready(&mut self) -> bool {
        if self.script.open.is_none() {
            self.status = "Ouvrez un script d’abord.".into();
            return false;
        }
        self.script.editing = false;
        self.script.prompt_active = true;
        true
    }

    /// Opens the find bar, with the replace field if `replace`. A selection on
    /// one line becomes the query.
    pub(crate) fn open_find(&mut self, replace: bool) {
        if !self.prompt_ready() {
            return;
        }
        let open = self.script.open.as_ref().unwrap();
        let selected = open.buffer.selected_text().filter(|text| !text.contains('\n'));
        let previous = match self.script.prompt.take() {
            Some(Prompt::Find(bar)) => Some(bar),
            _ => self.script.last_find.take(),
        };
        let query = selected.or_else(|| previous.as_ref().map(|bar| bar.query.clone())).unwrap_or_default();
        let replacement = previous.as_ref().and_then(|bar| bar.replace.clone()).unwrap_or_default();
        self.script.prompt = Some(Prompt::Find(FindBar {
            query,
            replace: replace.then_some(replacement),
            field: Field::Query,
            case: previous.is_some_and(|bar| bar.case),
        }));
        self.find_from_selection();
    }

    pub(crate) fn open_goto_line(&mut self) {
        if self.prompt_ready() {
            self.script.prompt = Some(Prompt::Line(String::new()));
        }
    }

    fn find_query(&self) -> Option<(&OpenScript, &FindBar)> {
        match (&self.script.open, &self.script.prompt) {
            (Some(open), Some(Prompt::Find(bar))) => Some((open, bar)),
            _ => None,
        }
    }

    /// The query's places in the open script.
    pub(crate) fn find_results(&self) -> Vec<(Pos, Pos)> {
        self.find_query().map(|(open, bar)| open.buffer.find_all(&bar.query, bar.case)).unwrap_or_default()
    }

    /// Selects a result and shows its line.
    fn select_result(&mut self, (start, end): (Pos, Pos)) {
        if let Some(open) = self.script.open.as_mut() {
            open.buffer.select(start, end);
            self.script.scroll.scroll_to_item(start.line, ScrollStrategy::Center);
        }
    }

    /// After the query changed: the first result from the selection's start.
    fn find_from_selection(&mut self) {
        let Some((open, _)) = self.find_query() else { return };
        let from = open.buffer.selection().map_or(open.buffer.cursor, |(start, _)| start);
        let results = self.find_results();
        if let Some(result) = results.iter().find(|(start, _)| *start >= from).or(results.first()) {
            self.select_result(*result);
        }
    }

    /// The next result after the cursor, or the one before the selection, around the ends.
    pub(crate) fn find_step(&mut self, forward: bool) {
        let Some((open, _)) = self.find_query() else { return };
        let (start, end) = open.buffer.selection().unwrap_or((open.buffer.cursor, open.buffer.cursor));
        let results = self.find_results();
        let result = if forward {
            results.iter().find(|(from, _)| *from >= end).or(results.first())
        } else {
            results.iter().rev().find(|(_, to)| *to <= start).or(results.last())
        };
        match result {
            Some(result) => self.select_result(*result),
            None => self.status = "Aucun résultat.".into(),
        }
    }

    /// Which result is selected, from 1, and how many there are.
    pub(crate) fn find_count(&self) -> (Option<usize>, usize) {
        let results = self.find_results();
        let selected = self.find_query().and_then(|(open, _)| open.buffer.selection());
        (selected.and_then(|selected| results.iter().position(|result| *result == selected).map(|index| index + 1)), results.len())
    }

    /// Replaces the selected result, then selects the next one.
    pub(crate) fn replace_one(&mut self) {
        let Some((open, bar)) = self.find_query() else { return };
        let replacement = bar.replace.clone().unwrap_or_default();
        let selected = open.buffer.selection();
        if selected.is_some_and(|selected| self.find_results().contains(&selected)) {
            let open = self.script.open.as_mut().unwrap();
            open.buffer.insert(&replacement);
        }
        self.find_step(true);
    }

    /// Replaces every result, in one undo step.
    pub(crate) fn replace_all(&mut self) {
        let Some((open, bar)) = self.find_query() else { return };
        let replacement = bar.replace.clone().unwrap_or_default();
        let results = self.find_results();
        if results.is_empty() {
            self.status = "Aucun résultat.".into();
            return;
        }
        let mut lines = open.buffer.lines().to_vec();
        for (start, end) in results.iter().rev() {
            lines[start.line].replace_range(start.col..end.col, &replacement);
        }
        let text = lines.join("\n");
        let open = self.script.open.as_mut().unwrap();
        open.buffer.replace_all(&text);
        self.status = format!("{} remplacement{}.", results.len(), if results.len() == 1 { "" } else { "s" });
    }

    /// Back to the text, the selection kept.
    fn close_prompt(&mut self) {
        self.script.prompt_active = false;
        // Godot keeps the query for the next time.
        if let Some(Prompt::Find(bar)) = self.script.prompt.take() {
            self.script.last_find = Some(bar);
        }
        self.script.editing = true;
    }

    /// Takes the keys while the bar has them.
    pub(crate) fn script_prompt_key(&mut self, key: &Keystroke, window: &mut gpui::Window, cx: &mut Context<Self>) -> bool {
        if !self.script.prompt_active || self.script.prompt.is_none() {
            return false;
        }
        let m = &key.modifiers;
        match (key.key.as_str(), self.script.prompt.as_mut().unwrap()) {
            ("escape", _) => self.close_prompt(),
            ("f" | "r", _) if m.platform && m.shift => self.open_find_files(key.key == "r", cx),
            ("f", Prompt::Find(bar)) if m.platform => {
                // ⌘F again, or ⌥⌘F to show the replace field.
                if m.alt && bar.replace.is_none() {
                    bar.replace = Some(String::new());
                }
                bar.field = if m.alt { Field::Replace } else { Field::Query };
            }
            ("l", _) if m.platform => self.open_goto_line(),
            ("j", _) if m.platform && m.control => self.open_goto_function(),
            ("z", _) if m.platform => {
                // Undo and redo still act on the script, a replacement included.
                self.script_undo(m.shift, window, cx);
            }
            ("g", Prompt::Find(_)) if m.platform => self.find_step(!m.shift),
            ("enter", Prompt::Find(bar)) => match bar.field {
                Field::Replace if m.platform => self.replace_all(),
                Field::Replace => self.replace_one(),
                Field::Query => self.find_step(!m.shift),
            },
            ("tab", Prompt::Find(bar)) => {
                if bar.replace.is_some() {
                    bar.field = if bar.field == Field::Query { Field::Replace } else { Field::Query };
                }
            }
            ("c", Prompt::Find(bar)) if m.alt && m.platform => bar.case = !bar.case,
            ("backspace", Prompt::Find(bar)) => {
                let field = if bar.field == Field::Query { &mut bar.query } else { bar.replace.get_or_insert_default() };
                field.pop();
                if bar.field == Field::Query {
                    self.find_from_selection();
                }
            }
            ("backspace", Prompt::Line(text)) => {
                text.pop();
            }
            ("backspace", Prompt::Function { query, selected }) => {
                query.pop();
                *selected = 0;
            }
            ("up", Prompt::Function { selected, .. }) => *selected = selected.saturating_sub(1),
            ("down", Prompt::Function { selected, .. }) => *selected += 1,
            ("enter", Prompt::Function { selected, .. }) => {
                let index = *selected;
                let choices = self.function_choices();
                match choices.get(index.min(choices.len().saturating_sub(1))).cloned() {
                    Some(function) => self.choose_function(function),
                    None => self.status = "Aucune fonction.".into(),
                }
            }
            ("enter", Prompt::Line(text)) => {
                let line = text.parse::<usize>().ok().filter(|line| *line > 0);
                self.close_prompt();
                if let (Some(line), Some(open)) = (line, self.script.open.as_mut()) {
                    let line = (line - 1).min(open.buffer.lines().len() - 1);
                    open.buffer.set_cursor(Pos::new(line, 0), false);
                    self.script.scroll.scroll_to_item(line, ScrollStrategy::Center);
                }
            }
            (_, prompt) => {
                let Some(text) = typed_text(key).filter(|_| !m.platform && !m.control) else {
                    // Other shortcuts do nothing while the bar has the keys.
                    return m.platform || m.control;
                };
                match prompt {
                    Prompt::Line(line) => line.extend(text.chars().filter(char::is_ascii_digit)),
                    Prompt::Function { query, selected } => {
                        query.push_str(text);
                        *selected = 0;
                    }
                    Prompt::Find(bar) if bar.field == Field::Replace => bar.replace.get_or_insert_default().push_str(text),
                    Prompt::Find(bar) => {
                        bar.query.push_str(text);
                        self.find_from_selection();
                    }
                }
            }
        }
        true
    }

    /// The bar under the text while finding or going to a line.
    pub(crate) fn script_prompt_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let palette = theme::get();
        let active = self.script.prompt_active;
        let field = |id: &'static str, label: &'static str, text: &str, focused: bool, which: Option<Field>, cx: &mut Context<Self>| {
            div()
                .id(id)
                .relative()
                .children(self.point_of(format!("prompt:{id}"), cx))
                .flex()
                .items_center()
                .gap_2()
                .child(div().text_color(rgb(palette.muted)).child(label))
                .child(
                    div()
                        .w(px(180.))
                        .h(theme::tall(20.))
                        .px_1()
                        .flex()
                        .items_center()
                        .rounded(crate::theme::small())
                        .bg(rgb(palette.field))
                        .border_1()
                        .border_color(rgb(if focused { palette.accent } else { palette.border }))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(text.to_owned())
                        .when(focused, |input| input.child(div().w(px(1.)).h(px(14.)).bg(rgb(palette.text)))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.script.prompt_active = true;
                    this.script.editing = false;
                    if let (Some(which), Some(Prompt::Find(bar))) = (which, this.script.prompt.as_mut()) {
                        bar.field = which;
                    }
                    cx.notify();
                }))
        };
        let button = |id: &'static str, label: String, on: bool, cx: &mut Context<Self>, run: fn(&mut Workbench)| {
            div()
                .id(id)
                .relative()
                .children(self.point_of(format!("prompt:{id}"), cx))
                .px_2()
                .h(theme::tall(20.))
                .flex()
                .items_center()
                .rounded(crate::theme::small())
                .cursor_pointer()
                .when(on, |button| button.bg(rgb(palette.accent)).text_color(rgb(palette.accent_ink)))
                .hover(|button| button.bg(rgb(palette.hover)))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    run(this);
                    cx.notify();
                }))
        };
        // Godot's find bar draws these as icons.
        let icon = |id: &'static str, icon: &str, tip: &'static str, on: bool, cx: &mut Context<Self>, run: fn(&mut Workbench)| {
            theme::icon_control(icon, on)
                .size(theme::tall(22.))
                .id(id)
                .relative()
                .children(self.point_of(format!("prompt:{id}"), cx))
                .tooltip(theme::hint(tip))
                .on_click(cx.listener(move |this, _, _, cx| {
                    run(this);
                    cx.notify();
                }))
        };
        let row = || div().flex().items_center().gap_2();
        let bar = div()
            .flex_none()
            .w_full()
            .px_3()
            .py_1()
            .flex()
            .flex_col()
            .gap_1()
            .border_t_1()
            .border_color(rgb(palette.border))
            .text_size(theme::text(12.));
        match self.script.prompt.as_ref()? {
            Prompt::Function { query, selected } => {
                let choices = self.function_choices();
                let chosen = (*selected).min(choices.len().saturating_sub(1));
                let list = div().flex().flex_col().children(choices.into_iter().take(LISTED).enumerate().map(|(index, function)| {
                    let line = function.line;
                    div()
                        .id(("function", index))
                        .relative()
                        .children(self.point_of(format!("prompt:function:{}", function.line), cx))
                        .px_1()
                        .flex()
                        .gap_3()
                        .rounded(crate::theme::small())
                        .cursor_pointer()
                        .when(index == chosen, |row| row.bg(rgb(palette.selected)))
                        .hover(|row| row.bg(rgb(palette.hover)))
                        .child(div().flex_1().child(function.name.clone()))
                        .child(div().text_color(rgb(palette.muted)).child(format!("ligne {}", line + 1)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.choose_function(function.clone());
                            cx.notify();
                        }))
                }));
                Some(bar.child(list).child(row().child(field("goto-function", "Aller à la fonction", query, active, None, cx))))
            }
            Prompt::Line(text) => {
                let total = self.script.open.as_ref().map_or(0, |open| open.buffer.lines().len());
                Some(bar.child(
                    row()
                        .child(field("goto-line", "Aller à la ligne", text, active, None, cx))
                        .child(div().text_color(rgb(palette.muted)).child(format!("sur {total}"))),
                ))
            }
            Prompt::Find(find) => {
                let (selected, total) = self.find_count();
                let count = match (selected, total) {
                    (_, 0) if find.query.is_empty() => String::new(),
                    (_, 0) => "Aucun résultat".into(),
                    (Some(index), total) => format!("{index} sur {total}"),
                    (None, total) => format!("{total} résultat{}", if total == 1 { "" } else { "s" }),
                };
                let query_focused = active && find.field == Field::Query;
                let mut bar = bar.child(
                    row()
                        .child(field("find-query", "Chercher", &find.query, query_focused, Some(Field::Query), cx))
                        .child(div().min_w(px(80.)).text_color(rgb(if total == 0 && !find.query.is_empty() { palette.muted } else { palette.text })).child(count))
                        .child(icon("find-previous", crate::icons::PREVIOUS, "Correspondance précédente", false, cx, |this| this.find_step(false)))
                        .child(icon("find-next", crate::icons::NEXT, "Correspondance suivante", false, cx, |this| this.find_step(true)))
                        .child(icon("find-case", crate::icons::MATCH_CASE, "Sensible à la casse", find.case, cx, |this| {
                            if let Some(Prompt::Find(bar)) = this.script.prompt.as_mut() {
                                bar.case = !bar.case;
                            }
                        }))
                        .child(icon("find-close", crate::icons::CLOSE, "Fermer", false, cx, |this| this.close_prompt())),
                );
                if let Some(replace) = &find.replace {
                    bar = bar.child(
                        row()
                            .child(field("find-replace", "Remplacer", replace, active && find.field == Field::Replace, Some(Field::Replace), cx))
                            .child(button("replace-one", "Remplacer".into(), false, cx, |this| this.replace_one()))
                            .child(button("replace-all", "Tout remplacer".into(), false, cx, |this| this.replace_all())),
                    );
                }
                Some(bar)
            }
        }
    }
}

#[cfg(test)]
mod word_tests {
    #[test]
    fn a_word_after_a_wide_character() {
        assert_eq!(super::word_at("x\u{3000}speed = 1", 6), "speed");
        assert_eq!(super::word_at("speed", 2), "speed");
    }
}
