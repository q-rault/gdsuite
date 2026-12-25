use std::{ops::Range, rc::Rc, sync::Arc};

use gpui::{
    App, AppContext as _, Context, Entity, EntityInputHandler as _, Focusable as _, HighlightStyle,
    InputPreference, SharedString, Styled, Subscription, Window, px, rgb, rgba,
};
use gpui_component::{
    Theme,
    highlighter::{Diagnostic, DiagnosticSeverity},
    input::{
        Editor, EditorState, FoldRange, GutterStyle, HighlightStyleResolver, InputEdit, InputEvent,
        InputHighlighter, LineDecoration, LineDecorationCollection, LineDecorationProvider,
        Position, RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, Redo, Rope, TabSize, Undo,
    },
};

use crate::layout::Panel;
use super::outline::{Language, Outline};
use super::{navigate, ERROR_LINE, FONT, FONT_SIZE, OpenScript, Pos, Severity, Workbench, highlight};

pub(crate) fn init(cx: &mut App) {
    gpui_component::init(cx);
    use gpui_component::input::{
        IndentationRules, language_config::LanguageConfig, set_language_config,
    };
    set_language_config(
        "gdscript",
        LanguageConfig::default().indentation_rules(IndentationRules::new(
            regex::Regex::new(r"[{\[(:]\s*$").unwrap(),
            regex::Regex::new(r"^\s*[}\])]").unwrap(),
        )),
        cx,
    );
    set_language_config(
        "gdshader",
        LanguageConfig::default().indentation_rules(IndentationRules::new(
            regex::Regex::new(r"[{\[(]\s*$").unwrap(),
            regex::Regex::new(r"^\s*[}\])]").unwrap(),
        )),
        cx,
    );
    paint(cx);
}

/// Gives the colors in use to the text editor. Call it when they change.
pub(crate) fn paint(cx: &mut App) {
    let palette = crate::theme::get();
    let theme = Theme::global_mut(cx);
    theme.colors.foreground = rgba(highlight::Role::Text.color()).into();
    theme.colors.selection = rgba(palette.accent << 8 | 0x66).into();
    theme.colors.caret = rgb(palette.ink()).into();
    let style = &mut Arc::make_mut(&mut theme.highlight_theme).style;
    style.editor_background = Some(rgb(palette.code).into());
    style.editor_active_line = Some(rgba(palette.ink() << 8 | 0x12).into());
}

/// Colors a file by its language.
struct GdscriptHighlighter {
    language: Language,
    colors: highlight::Colors,
}

impl InputHighlighter for GdscriptHighlighter {
    fn language(&self) -> SharedString {
        self.language.name().into()
    }

    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        let text = text.to_string();
        match edit {
            Some(edit) => self.colors.edit(&text, edit.start_byte, edit.old_end_byte, edit.new_end_byte),
            None => self.colors.read_all(&text),
        }
    }

    fn styles(
        &self,
        range: &Range<usize>,
        _: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut runs = Vec::new();
        let mut start = range.start;
        let spans = &self.colors.spans;
        let first = spans.partition_point(|(span, _)| span.end <= start);
        for (span, role) in &spans[first..] {
            if span.start >= range.end {
                break;
            }
            if start < span.start {
                runs.push((start..span.start, HighlightStyle::default()));
            }
            start = span.end.min(range.end);
            let style = HighlightStyle { color: Some(rgba(role.color()).into()), ..Default::default() };
            runs.push((span.start.max(range.start)..start, style));
        }
        if start < range.end {
            runs.push((start..range.end, HighlightStyle::default()));
        }
        runs
    }

    fn fold_ranges(&self, text: &Rope) -> Vec<FoldRange> {
        let text = text.to_string();
        let blocks = match self.language {
            Language::Script => super::godot_panel::script_blocks(&text),
            Language::Shader => super::godot_panel::blocks(&text),
            other => Outline::read(&text, other).scopes.into_iter().map(|scope| (scope.start, scope.end)).collect(),
        };
        blocks.into_iter().map(|(start, end)| FoldRange::new(start, end)).collect()
    }
}

struct ErrorLines(Vec<usize>);

impl LineDecorationProvider for ErrorLines {
    fn line_decorations(&self, rows: Range<usize>, _: &App) -> Vec<LineDecoration> {
        self.0
            .iter()
            .filter(|row| rows.contains(row))
            .map(|&row| LineDecoration::new(row).with_background(rgba(ERROR_LINE).into()))
            .collect()
    }
}

/// The breakpoints and the line where the game is stopped, beside the numbers,
/// or the bookmarks of a shader.
struct Marks {
    bookmarks: Vec<usize>,
    breakpoints: Vec<usize>,
    stopped: Option<usize>,
    shown: bool,
}

impl LineDecorationProvider for Marks {
    fn line_decorations(&self, rows: Range<usize>, _: &App) -> Vec<LineDecoration> {
        let icon = |line: LineDecoration, name: &str, color: u32| match crate::icons::path(name) {
            Some(path) => line.with_gutter_icon(path, rgb(color).into()),
            None => line.with_background(rgba(color << 8 | 0x40).into()),
        };
        let stopped = self.stopped.map(|row| {
            icon(LineDecoration::new(row), crate::icons::STOPPED_LINE, super::STOPPED).with_background(rgba(super::STOPPED << 8 | 0x26).into())
        });
        self.breakpoints
            .iter()
            .filter(|row| self.stopped != Some(**row))
            .map(|&row| icon(LineDecoration::new(row), crate::icons::BREAKPOINT, super::BREAKPOINT))
            .chain(stopped)
            .chain(self.bookmarks.iter().map(|&row| LineDecoration::new(row).with_background(rgba(super::BOOKMARK << 8 | 0x40).into())))
            .filter(|line| rows.contains(&line.row()))
            .collect()
    }

    fn has_gutter_icons(&self) -> bool {
        self.shown
    }
}

pub(crate) struct Component {
    pub(crate) state: Entity<EditorState>,
    _subscription: Subscription,
    pub(super) saved_text: String,
    errors: LineDecorationCollection,
    marks: LineDecorationCollection,
    shown_marks: (Vec<usize>, Option<usize>),
    shown_bookmarks: Vec<usize>,
    /// The find bar's results, in Godot's colors: a fill and a frame.
    found: (RangeDecorationCollection, RangeDecorationCollection),
    pub(crate) shown_results: Vec<(Pos, Pos)>,
    /// Whether an input method was composing at the last frame.
    pub(crate) marked: bool,
    analyzed: Option<u64>,
    version: u64,
    selection: (Pos, Option<Pos>),
    /// The cursor seen last, and the frames left to move it from under the sticky lines.
    pub(super) uncovered: (Pos, u8),
}

/// Tells macOS's input method to drop its composition, which the editor
/// already kept as text. GPUI does the same when a click ends a composition.
fn discard_marked_text(window: &Window) {
    use objc2::{msg_send, runtime::AnyObject};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else { return };
    unsafe {
        let view: &AnyObject = appkit.ns_view.cast().as_ref();
        let context: *mut AnyObject = msg_send![view, inputContext];
        if let Some(context) = context.as_ref() {
            let _: () = msg_send![context, discardMarkedText];
        }
    }
}

pub(super) fn position(text: &str, offset: usize) -> Pos {
    let before = &text[..offset];
    let col = before
        .rsplit_once('\n')
        .map_or(before.len(), |(_, line)| line.len());
    Pos::new(before.bytes().filter(|&byte| byte == b'\n').count(), col)
}

pub(super) fn offset(open: &OpenScript, pos: Pos) -> usize {
    open.buffer.lines()[..pos.line]
        .iter()
        .map(|line| line.len() + 1)
        .sum::<usize>()
        + pos.col
}

fn utf16_column(line: &str, byte: usize) -> u32 {
    line.char_indices()
        .take_while(|(index, _)| *index < byte)
        .map(|(_, ch)| ch.len_utf16() as u32)
        .sum()
}

impl Workbench {
    /// The editor lost the focus, or the window was deactivated.
    pub(crate) fn script_component_blurred(&mut self, window: &Window, cx: &App) {
        let Some(component) = self.script.open.as_mut().and_then(|open| open.component.as_mut()) else {
            return;
        };
        // On a blur the editor keeps a composition as typed text. The input
        // method must drop its own copy, or it types it again when the input
        // source changes.
        if std::mem::take(&mut component.marked) {
            discard_marked_text(window);
        }
        // The editor reports a blur when another application is activated, but
        // keeps the focus: Godot's W, E and R must still type when the window
        // comes back.
        self.script.editing = component.state.read(cx).focus_handle(cx).is_focused(window);
    }

    pub(crate) fn script_component_focused(&self, window: &Window, cx: &App) -> bool {
        self.script
            .open
            .as_ref()
            .and_then(|open| open.component.as_ref())
            .is_some_and(|component| component.state.read(cx).focus_handle(cx).is_focused(window))
    }

    /// Brings the editors shown up to date with their texts.
    pub(crate) fn sync_script_components(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_script_component(window, cx);
        let other = if self.script.shaders { Panel::Script } else { Panel::Shader };
        if self.panel_shown(other) {
            self.script.swap();
            self.sync_script_component(window, cx);
            // It has the focus without a click: it stays in hand.
            if !self.script.editing {
                self.script.swap();
            }
        }
    }

    /// The editor in hand sees the keys before the bindings. There is one watch
    /// for all of them: ⌘W would also close the file shown next.
    fn watch_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.script.keys.is_some() {
            return;
        }
        let workbench = cx.entity().downgrade();
        let window_id = window.window_handle().window_id();
        self.script.keys = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() != window_id || event.input_preference == InputPreference::CharacterInput {
                return;
            }
            if workbench.update(cx, |this, cx| this.component_key(&event.keystroke, window, cx)).unwrap_or(false) {
                cx.stop_propagation();
            }
        }));
    }

    fn sync_script_component(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.watch_keys(window, cx);
        self.follow_script_edits();
        let results = self.find_results();
        let marks = self.script_marks();
        let wrap = self.script.ui.wrap && crate::theme::godot();
        let Some(open) = self.script.open.as_mut() else {
            return;
        };
        let version = open.buffer.version();
        let selection = (open.buffer.cursor, open.buffer.anchor);
        open.component.get_or_insert_with(|| {
            let text = open.buffer.text_lf();
            let saved_text = text.clone();
            let (language, script) = (open.language, open.language == Language::Script);
            let state = cx.new(|cx| {
                let mut state = EditorState::new(window, cx)
                    .language(language.name())
                    .folding(true)
                    .soft_wrap(wrap)
                    .searchable(false)
                    .tab_size(TabSize {
                        tab_size: 4,
                        hard_tabs: true,
                    })
                    .default_value(text);
                state.set_highlighter_factory(
                    Rc::new(move |_| Some(Box::new(GdscriptHighlighter { language, colors: highlight::Colors::new(language) }))),
                    cx,
                );
                state
            });
            let errors = state.update(cx, |state, cx| {
                state.create_line_decorations_collection(Rc::new(ErrorLines(Vec::new())), cx)
            });
            let marks = state.update(cx, |state, cx| {
                let empty = Marks { bookmarks: Vec::new(), breakpoints: Vec::new(), stopped: None, shown: script };
                state.create_line_decorations_collection(Rc::new(empty), cx)
            });
            let found = state.update(cx, |state, cx| {
                (
                    state.create_range_decorations_collection(Vec::new(), cx),
                    state.create_range_decorations_collection(Vec::new(), cx),
                )
            });
            let subscription = cx.subscribe_in(&state, window, |this, state, event, window, cx| {
                if let Some(component) = this
                    .script
                    .open
                    .as_ref()
                    .and_then(|open| open.component.as_ref())
                    && component.state == *state
                {
                    match event {
                        InputEvent::Focus => this.script.editing = true,
                        InputEvent::Blur => this.script_component_blurred(window, cx),
                        InputEvent::Change => this.script_component_changed(cx),
                        InputEvent::PressEnter { .. } => {}
                    }
                    cx.notify();
                } else if matches!(event, InputEvent::Blur)
                    && let Some(component) = this.script.aside.open.as_mut().and_then(|open| open.component.as_mut())
                    && component.state == *state
                    && std::mem::take(&mut component.marked)
                {
                    // Left for the other editor in the middle of a composition.
                    discard_marked_text(window);
                }
            });
            Component {
                state,
                _subscription: subscription,
                saved_text,
                errors,
                marks,
                shown_marks: Default::default(),
                shown_bookmarks: Vec::new(),
                found,
                shown_results: Vec::new(),
                marked: false,
                analyzed: None,
                version,
                // The component starts at the beginning even when a navigation
                // command placed the host cursor before this editor existed.
                selection: (Pos::default(), None),
                uncovered: Default::default(),
            }
        });
        let component = open.component.as_ref().unwrap();
        let state = component.state.clone();
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        if self.script.prompt_active && focused {
            self.focus.focus(window, cx);
        } else if focused && !self.script.editing {
            // Focus given while the window was inactive emits no focus event:
            // the editor still types, and Godot's W, E and R must not act.
            self.script.editing = true;
        } else if self.script.editing
            && !self.script.prompt_active
            && !state.read(cx).focus_handle(cx).is_focused(window)
        {
            state.update(cx, |state, cx| state.focus(window, cx));
        }
        let cursor = offset(open, selection.0);
        let ranges: Vec<Range<usize>> =
            results.iter().map(|&(start, end)| offset(open, start)..offset(open, end)).collect();
        let anchor = selection.1.map_or(cursor, |pos| offset(open, pos));
        let component = open.component.as_mut().unwrap();

        if component.version != version || component.selection != selection {
            state.update(cx, |state, cx| {
                if component.version != version {
                    state.set_selected_range(0..state.text().len(), cx);
                    state.replace(open.buffer.text_lf(), window, cx);
                }
                state.set_selected_range_with_direction(
                    cursor.min(anchor)..cursor.max(anchor),
                    cursor < anchor,
                    cx,
                );
                // A place reached by a command is never hidden by a fold.
                state.unfold_at(state.cursor_position(), cx);
            });
            component.version = version;
            component.selection = selection;
        }
        component.marked = state.update(cx, |state, cx| state.marked_text_range(window, cx)).is_some();
        if component.shown_marks != marks || component.shown_bookmarks != open.bookmarks {
            let (breakpoints, stopped) = marks.clone();
            component.marks.set_provider(Rc::new(Marks { bookmarks: open.bookmarks.clone(), breakpoints, stopped, shown: open.language == Language::Script }), cx);
            component.shown_marks = marks;
            component.shown_bookmarks = open.bookmarks.clone();
        }
        if component.shown_results != results {
            let decorations = |style, color: u32| {
                ranges
                    .iter()
                    .map(|range| RangeDecoration::new(range.clone()).with_style(style).with_color(rgba(color).into()))
                    .collect()
            };
            component.found.0.set(decorations(RangeDecorationStyle::Fill, navigate::RESULT), cx);
            component.found.1.set(decorations(RangeDecorationStyle::Frame, navigate::RESULT_BORDER), cx);
            component.shown_results = results;
        }
        if component.analyzed != open.analyzed {
            component.analyzed = open.analyzed;
            let mut rows = Vec::new();
            state.update(cx, |state, cx| {
                let text = state.text().clone();
                if let Some(set) = state.diagnostics_mut() {
                    set.reset(&text);
                    for diagnostic in open.diagnostics.iter() {
                        let Some(line) = open.buffer.lines().get(diagnostic.line) else {
                            continue;
                        };
                        let row = diagnostic.line as u32;
                        let start = Position::new(row, utf16_column(line, diagnostic.range.start));
                        let end = Position::new(row, utf16_column(line, diagnostic.range.end));
                        let severity = if diagnostic.severity == Severity::Error {
                            rows.push(diagnostic.line);
                            DiagnosticSeverity::Error
                        } else {
                            DiagnosticSeverity::Warning
                        };
                        set.push(
                            Diagnostic::new(start..end, diagnostic.message.clone())
                                .with_severity(severity),
                        );
                    }
                }
                cx.notify();
            });
            rows.dedup();
            component.errors.set_provider(Rc::new(ErrorLines(rows)), cx);
        }
    }

    fn component_key(
        &mut self,
        key: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !(self.script.editing || self.script.prompt_active) {
            return false;
        }
        let Some(component) = self
            .script
            .open
            .as_ref()
            .and_then(|open| open.component.as_ref())
        else {
            return false;
        };
        let composing = component.state.update(cx, |state, cx| {
            state.marked_text_range(window, cx).is_some()
        });
        if composing {
            return false;
        }
        self.script_component_changed(cx);
        if self.code_key(key, window, cx) || self.script_prompt_key(key, window, cx) || self.script_key(key, window, cx) {
            self.sync_script_component(window, cx);
            cx.notify();
            return true;
        }
        false
    }

    pub(crate) fn script_undo(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.script.open.as_mut() else {
            return;
        };
        if let Some(component) = &open.component {
            let focus = component.state.focus_handle(cx);
            let action: &dyn gpui::Action = if redo { &Redo } else { &Undo };
            focus.dispatch_action(action, window, cx);
            self.pull_script_component(cx);
        } else if redo {
            open.buffer.redo();
        } else {
            open.buffer.undo();
        }
    }

    pub(crate) fn script_component_changed(&mut self, cx: &mut Context<Self>) {
        let version = self.script.open.as_ref().map(|open| open.buffer.version());
        self.pull_script_component(cx);
        let Some(open) = self.script.open.as_ref() else {
            return;
        };
        if version == Some(open.buffer.version()) {
            return;
        }
        self.script.armed = None;
        let cursor = open.buffer.cursor;
        let word = open.buffer.line(cursor.line)[..cursor.col]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.' | '$' | '%' | '/' | '"' | '\''));
        if word {
            self.refresh_completion(false, cx);
        } else {
            self.script.completion = None;
            self.script.asked = None;
        }
        cx.notify();
    }

    pub(crate) fn pull_script_component(&mut self, cx: &App) {
        let Some(open) = self.script.open.as_mut() else {
            return;
        };
        let Some(component) = open.component.as_mut() else {
            return;
        };
        if component.version != open.buffer.version()
            || component.selection != (open.buffer.cursor, open.buffer.anchor)
        {
            return;
        }
        let state = component.state.read(cx);
        let text = state.value();
        let cursor = position(&text, state.cursor());
        let range = state.selected_range();
        let anchor = (!range.is_empty()).then(|| {
            position(
                &text,
                if state.cursor() == range.start {
                    range.end
                } else {
                    range.start
                },
            )
        });
        if text.as_ref() != open.buffer.text_lf() {
            open.buffer.replace_all(&text);
            if text.as_ref() == component.saved_text {
                open.buffer.mark_saved();
            }
        }
        open.buffer.cursor = cursor;
        open.buffer.anchor = anchor;
        component.version = open.buffer.version();
        component.selection = (cursor, anchor);
    }
}

pub(super) fn editor(state: &Entity<EditorState>, scale: f32) -> Editor {
    Editor::new(state)
        .font_family(FONT)
        .text_size(px((FONT_SIZE * scale).round()))
        .line_height(px((super::LINE * scale).round()))
        .gutter_style(
            GutterStyle::default()
                .with_line_number_color(rgba(crate::theme::get().ink() << 8 | 0x80).into())
                .with_active_line_number_color(rgba(crate::theme::get().ink() << 8 | 0xbf).into()),
        )
        .bordered(false)
        .h(gpui::relative(1.0))
}
