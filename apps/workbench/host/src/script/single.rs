//! The code editor of the Zones, Duo, Documents and Objet interfaces. One
//! editor shows every text file. Over it, a path says where the cursor is: its
//! file opens the list of the open ones, its last part the list of what the
//! file holds. The first lines of the blocks around the text stay in sight.

use super::component::Component;
use super::outline::{Language, Symbol};
use super::{FONT, FONT_SIZE, LINE, OpenScript, Pos, highlight};
use crate::commands::{Command, ProfileId};
use crate::layout::Panel;
use crate::{Workbench, icons, theme};
use crate::system::PathText as _;
use gpui::{ClickEvent, Context, Div, HighlightStyle, MouseButton, SharedString, Stateful, StyledText, div, prelude::*, px, rgb, rgba};
use std::path::{Path, PathBuf};

/// The list open under the path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Trail {
    Files,
    Symbols,
}

/// How the code follows the selection in Autour de l’objet.
#[derive(Default)]
pub(crate) struct Follows {
    /// The scene and the node the code was last looked for.
    node: Option<(String, String)>,
    /// The name of the selected node, when it has no script.
    pub(crate) missing: Option<String>,
    /// A file opened by a selection: the next one closes it if nobody edited it.
    opened: Option<PathBuf>,
}

/// The files the editor does not try to read as text.
const PICTURES: [&str; 18] = ["png", "svg", "jpg", "jpeg", "webp", "exr", "hdr", "glb", "blend", "fbx", "wav", "ogg", "mp3", "res", "scn", "ttf", "otf", "ctex"];

/// Whether a file may open in the code editor.
pub(crate) fn is_text(path: &Path) -> bool {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    extension.is_none_or(|extension| !PICTURES.contains(&extension.as_str()))
}

impl Workbench {
    pub(super) fn single_code_panel(&self, shaders: bool, cx: &mut Context<Self>) -> Div {
        let panel = if shaders { Panel::Shader } else { Panel::Script };
        let palette = theme::get();
        let held = self.script.shaders == shaders;
        let around = self.layout.interface() == ProfileId::Object;
        let missing = self.script.follows.missing.as_ref().filter(|_| around && held);
        let open = (if held { &self.script.open } else { &self.script.aside.open }).as_ref().filter(|_| missing.is_none());
        let path = div().flex().items_center().min_w_0().children(open.map(|open| self.trail(open, shaders, cx)));
        let panel_box = div().size_full().flex().flex_col().bg(rgb(palette.field)).child(self.pane_header(panel, "", Some([path, div()]), cx));
        if let Some(name) = missing {
            let attach = self.can_run(Command::AttachScript);
            return panel_box.child(
                div()
                    .p_3()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .text_color(rgb(palette.muted))
                    .child(format!("{name} n’a pas de script."))
                    .children(attach.then(|| {
                        theme::control("Attacher un script", false)
                            .gap_2()
                            .id("object-attach")
                            .relative()
                            .children(self.point_of("object:attach".into(), cx))
                            .on_click(cx.listener(|this, _, window, cx| this.run_command(Command::AttachScript, window, cx)))
                    })),
            );
        }
        let Some(open) = open else {
            return panel_box.child(
                div().p_3().text_size(theme::text(12.)).text_color(rgb(palette.muted)).child(crate::keys::label("Double-cliquez sur un fichier texte dans Fichiers, ou cherchez-le avec ⌘P. Scripts, shaders, scènes et réglages s’ouvrent tous ici.")),
            );
        };
        // The editor is created on the first render after the file opens.
        let Some(component) = &open.component else { return panel_box };
        let list = self.script.trail.filter(|_| held).map(|trail| self.trail_list(trail, open, cx));
        let prompt = if held { self.script_prompt_bar(cx) } else { None };
        let bar = matches!(open.language, Language::Script | Language::Shader).then(|| self.script_bar(open, cx));
        panel_box
            .child(self.code_area(open, component, shaders, cx).children(self.sticky_lines(open, component, shaders, cx)).children(list))
            .children(prompt)
            .children(bar)
    }

    /// Folder, file and function, each one after an arrow.
    fn trail(&self, open: &OpenScript, shaders: bool, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let arrow = || theme::icon("GuiTreeArrowRight", palette.disabled).size(px(12.));
        let more = || theme::icon(icons::MORE, palette.muted).size(px(12.));
        let part = |id: &'static str, trail: Trail, cx: &mut Context<Self>| {
            let shown = self.script.trail == Some(trail) && self.script.shaders == shaders;
            div()
                .id(id)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .h(theme::tall(24.))
                .px_1()
                .rounded(crate::theme::medium())
                .cursor_pointer()
                .when(shown, |part| part.bg(rgb(palette.selected)))
                .hover(|style| style.bg(rgb(palette.hover)))
                .children(self.point_of(id.into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.script.trail = (!shown).then_some(trail);
                        cx.notify();
                    }),
                )
        };
        let name = open.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let folder = Path::new(open.resource.trim_start_matches("res://")).parent().map(|folder| folder.slashed()).filter(|folder| !folder.is_empty());
        let outline = open.outline();
        let here = outline.symbol_at(open.buffer.cursor.line).map(|symbol| symbol.label.clone());
        // The tabs of Documents and Linear already have the names of the files.
        let tabs = self.layout.interface().documents();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .text_size(theme::text(12.))
            .children(folder.map(|folder| div().flex().flex_none().items_center().text_color(rgb(palette.muted)).child(folder).child(arrow())))
            .child(
                part("trail:file", Trail::Files, cx)
                    .child(file_picture(&name))
                    .child(name)
                    .children(open.buffer.dirty().then(|| theme::dot(palette.warning)))
                    .when(!tabs, |part| part.child(more())),
            )
            .children((!outline.symbols.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(arrow())
                    .child(part("trail:symbol", Trail::Symbols, cx).text_color(rgb(if here.is_some() { palette.text } else { palette.muted })).child(here.unwrap_or_else(|| "Aller à".into())).child(more()))
            }))
    }

    fn trail_list(&self, trail: Trail, open: &OpenScript, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let line = |id: SharedString, chosen: bool| {
            div()
                .id(id)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .h(theme::tall(24.))
                .px_2()
                .cursor_pointer()
                .when(chosen, |line| line.bg(rgb(palette.selected)))
                .hover(|style| style.bg(rgb(palette.hover)))
        };
        let lines: Vec<_> = match trail {
            Trail::Files => self
                .script
                .scripts()
                .enumerate()
                .map(|(index, open)| {
                    let name = open.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    line(format!("trail-file-{index}").into(), index == self.script.place)
                        .children(self.point_of(format!("trail:file:{name}"), cx))
                        .child(file_picture(&name))
                        .child(div().flex_none().child(name))
                        .child(div().flex_1().min_w_0().truncate().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(open.resource.clone()))
                        .children(open.buffer.dirty().then(|| theme::dot(palette.warning)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.script.trail = None;
                                this.script.show(index);
                                this.script.editing = true;
                                this.remember_tabs();
                                cx.notify();
                            }),
                        )
                        .child(theme::icon_quiet(icons::CLOSE).size(theme::tall(18.)).relative().children(self.point_of(format!("trail:close:{index}"), cx)).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_script(index);
                                cx.notify();
                            }),
                        ))
                })
                .collect(),
            Trail::Symbols => {
                let outline = open.outline();
                let here = outline.symbol_at(open.buffer.cursor.line).map(|symbol| symbol.line);
                outline
                    .symbols
                    .iter()
                    .map(|Symbol { label, line: row, depth }| {
                        let row = *row;
                        line(format!("trail-symbol-{row}").into(), here == Some(row))
                            .pl(px(8. + 14. * *depth as f32))
                            .children(self.point_of(format!("trail:symbol:{label}"), cx))
                            .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                            .child(div().flex_none().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child((row + 1).to_string()))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.script.trail = None;
                                    this.go_to_line(row);
                                    cx.notify();
                                }),
                            )
                    })
                    .collect()
            }
        };
        div()
            .id("trail-list")
            .children(self.point_of("floating:trail".into(), cx))
            .occlude()
            .absolute()
            .top(px(4.))
            .left(px(8.))
            .w(px(320.))
            .max_w(gpui::relative(0.95))
            .max_h(gpui::relative(0.9))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .py_1()
            .bg(rgb(palette.panel))
            .border_1()
            .border_color(rgb(palette.border))
            .rounded(crate::theme::medium())
            .shadow_md()
            .text_size(theme::text(12.))
            .children(lines)
    }

    /// Puts the cursor on the first word of a line.
    fn go_to_line(&mut self, line: usize) {
        let Some(open) = self.script.open.as_ref() else { return };
        let from = (open.path.clone(), open.buffer.cursor);
        let text = open.buffer.line(line.min(open.buffer.lines().len() - 1));
        let col = text.len() - text.trim_start().len();
        self.script.ui.leave(from);
        self.place_cursor(Pos::new(line, col));
    }

    /// The first lines of the blocks around the top of the text.
    fn sticky_rows(open: &OpenScript, component: &Component, cx: &gpui::App) -> Vec<usize> {
        let state = component.state.read(cx);
        let Some(height) = state.line_height().map(f32::from).filter(|height| *height > 0.) else { return Vec::new() };
        let map = state.display_map();
        let top = (-state.scroll_y_f64() / f64::from(height)).max(0.) as usize;
        let rows: Vec<usize> = (top..(top + 6).min(map.display_row_count())).map(|row| map.display_row_to_buffer_line(row)).collect();
        // A text shown for the first time may still be shorter than its outline.
        let count = open.buffer.lines().len();
        open.outline().sticky(&rows).into_iter().filter(|line| *line < count).collect()
    }

    fn sticky_lines(&self, open: &OpenScript, component: &Component, shaders: bool, cx: &mut Context<Self>) -> Option<Div> {
        let lines = Self::sticky_rows(open, component, cx);
        if lines.is_empty() {
            return None;
        }
        let palette = theme::get();
        // The text starts after the numbers, the breakpoints and the folds.
        let (gutter, start) = {
            let state = component.state.read(cx);
            let seen = state.visible_row_range().map_or(0, |rows| state.display_map().display_row_to_buffer_line(rows.start + 1));
            let at = super::component::offset(open, Pos::new(seen.min(open.buffer.lines().len() - 1), 0));
            let gutter = state.line_number_width();
            let start = state.range_to_bounds(&(at..at)).map(|bounds| bounds.left() - self.script.area_of(shaders).left() - state.scroll_offset().x);
            (gutter, start.unwrap_or(gutter + px(8.)))
        };
        Some(
            div()
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .pb(px(2.))
                .bg(rgb(palette.panel))
                .border_b_1()
                .border_color(rgb(palette.border))
                .shadow_md()
                .font_family(FONT)
                .text_size(px(FONT_SIZE))
                .children(lines.into_iter().map(|line| {
                    let text = open.buffer.line(line).replace('\t', "    ");
                    let spans = highlight::lines(&text, open.language).into_iter().next().unwrap_or_default();
                    let colors: Vec<_> = spans.into_iter().map(|(range, role)| (range, HighlightStyle { color: Some(rgba(role.color()).into()), ..Default::default() })).collect();
                    div()
                        .id(("sticky", line))
                        .relative()
                        .flex()
                        .w_full()
                        .h(px(LINE))
                        .line_height(px(LINE))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(palette.hover)))
                        .children(self.point_of(format!("sticky:{line}"), cx))
                        .child(div().flex_none().w(gutter).pr(px(24.)).text_right().text_color(rgba(0xffffff80)).child((line + 1).to_string()))
                        .child(div().absolute().left(start).right_0().overflow_hidden().whitespace_nowrap().text_color(rgba(highlight::Role::Text.color())).child(StyledText::new(text).with_highlights(colors)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.go_to_line(line);
                                cx.notify();
                            }),
                        )
                })),
        )
    }

    /// The sticky lines never hide the cursor: the text moves down after a jump.
    pub(crate) fn uncover_cursor(&mut self, cx: &mut Context<Self>) {
        if !self.layout.interface().modern() {
            return;
        }
        let Some(open) = self.script.open.as_mut() else { return };
        let cursor = open.buffer.cursor;
        let outline = open.outline();
        let Some(component) = open.component.as_mut() else { return };
        if component.uncovered.0 != cursor {
            // The editor scrolls to the cursor at its next layout.
            component.uncovered = (cursor, 3);
        }
        if component.uncovered.1 == 0 {
            return;
        }
        component.uncovered.1 -= 1;
        let depth = outline.scopes.iter().filter(|scope| scope.start < cursor.line && cursor.line < scope.end).count().min(5);
        component.state.update(cx, |state, cx| {
            let Some(height) = state.line_height().map(|height| f64::from(f32::from(height))) else { return };
            let row = state.display_map().buffer_line_to_display_row(cursor.line) as f64;
            let top = -state.scroll_y_f64() / height;
            if row >= top - 1. && row < top + depth as f64 {
                state.set_scroll_y_f64(-(row - depth as f64).max(0.) * height, cx);
            }
        });
        cx.notify();
    }

    /// Opens the chosen file as text, even a scene.
    pub(crate) fn open_as_text(&mut self, cx: &mut Context<Self>) {
        let Some(relative) = self.files.selected.as_ref().map(|name| self.files.directory.join(name)) else {
            self.status = "Choisissez un fichier.".into();
            return;
        };
        let resource = relative.slashed();
        if self.documents().any(|(scene, document)| scene == resource && document.scene_edited()) {
            self.status = "Enregistrez la scène avant de l’ouvrir comme texte.".into();
            return;
        }
        match self.files.absolute(&relative) {
            Ok(path) => self.open_script(&path, cx),
            Err(error) => self.status = format!("Impossible d’ouvrir le fichier. {error}"),
        }
    }

    /// In Autour de l’objet, the code is the one of the selected node.
    pub(crate) fn follow_selected_code(&mut self) {
        if self.layout.interface() != ProfileId::Object {
            self.script.follows = Follows::default();
            return;
        }
        let [path] = self.selected_paths.as_slice() else { return };
        let node = (self.scene.clone(), path.clone());
        if self.script.follows.node.as_ref() == Some(&node) || self.busy() {
            return;
        }
        let Some(row) = self.nodes.iter().find(|node| &node.path == path) else { return };
        // The script of an instance is in its own scene.
        let (name, resource) = (row.name.clone(), row.script_path.clone());
        self.script.follows.node = Some(node);
        let file = resource.strip_prefix("res://").and_then(|relative| self.files.absolute(Path::new(relative)).ok()?.real().ok());
        let Some(file) = file else {
            self.script.follows.missing = Some(name);
            return;
        };
        let known = self.script.find(&file).is_some();
        let status = self.status.clone();
        if !self.load_script(&file) {
            return;
        }
        self.status = status;
        let last = if known { None } else { Some(file.clone()) };
        if let Some(previous) = std::mem::replace(&mut self.script.follows.opened, last).filter(|previous| *previous != file) {
            self.drop_scripts(|open| open.path == previous && !open.buffer.dirty());
        }
    }

    /// The tabs of Documents and Linear: the scenes, then the files.
    pub(crate) fn document_tabs(&self, active: Panel, panels: &[Panel], cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let tab = |id: String, chosen: bool, picture: Div, name: String, dirty: bool, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(id.clone()))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(theme::tall(32.))
                .pl_2()
                .pr_1()
                .rounded_t(crate::theme::medium())
                .cursor_pointer()
                .text_size(theme::text(12.))
                .text_color(rgb(if chosen { palette.text } else { palette.muted }))
                .when(chosen, |tab| tab.bg(rgb(palette.panel)).border_t_2().border_color(rgb(palette.accent)))
                .when(!chosen, |tab| tab.hover(|style| style.bg(rgb(palette.hover))))
                .children(self.point_of(id, cx))
                .child(picture)
                .child(name)
                .children(dirty.then(|| theme::dot(palette.warning)))
        };
        let close = |id: String, cx: &mut Context<Self>| theme::icon_quiet(icons::CLOSE).size(theme::tall(18.)).id(SharedString::from(id.clone())).relative().children(self.point_of(id, cx));
        let mut tabs: Vec<Stateful<Div>> = Vec::new();
        let mut current = None;
        if panels.contains(&Panel::Viewport) {
            for index in 0..self.tabs.entries.len() {
                let scene = self.tab_scene(index).to_owned();
                let chosen = active == Panel::Viewport && index == self.tabs.active;
                current = current.or(chosen.then_some(tabs.len()));
                let name = self.new_scene_title(index).map_or_else(|| Path::new(&scene).file_name().unwrap_or_default().to_string_lossy().into_owned(), str::to_owned);
                let class = self.tab_class(index);
                let closes = close(format!("document:close:{scene}"), cx).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.close_scene(index);
                    cx.notify();
                }));
                tabs.push(tab(format!("document:{scene}"), chosen, crate::godot::picture(&class), name, self.tab_dirty(index), cx).child(closes).on_click(cx.listener(move |this, _, _, cx| {
                    if index != this.tabs.active
                        && let Err(error) = this.switch_tab(index)
                    {
                        this.status = error;
                    }
                    this.reveal_panel(Panel::Viewport, cx);
                    cx.notify();
                })));
            }
        }
        if panels.contains(&Panel::Script) {
            let (scripts, place) = if self.script.shaders { self.script.aside.list() } else { (self.script.scripts().collect(), self.script.place) };
            for (index, open) in scripts.into_iter().enumerate() {
                let name = open.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let file = open.resource.trim_start_matches("res://").to_owned();
                let closes = close(format!("document:close:{file}"), cx).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.take_editor(false, cx);
                    this.close_script(index);
                    if this.script.open.is_none() && this.layout.dock.as_ref().is_some_and(|dock| dock.contains(Panel::Viewport)) {
                        this.reveal_panel(Panel::Viewport, cx);
                    }
                    cx.notify();
                }));
                let chosen = active == Panel::Script && index == place;
                current = current.or(chosen.then_some(tabs.len()));
                tabs.push(tab(format!("document:{file}"), chosen, file_picture(&name), name, open.buffer.dirty(), cx).child(closes).on_click(cx.listener(move |this, _, _, cx| {
                    this.take_editor(false, cx);
                    this.script.show(index);
                    this.script.editing = true;
                    this.remember_tabs();
                    this.reveal_panel(Panel::Script, cx);
                    cx.notify();
                })));
            }
        }
        for panel in panels.iter().copied().filter(|panel| !matches!(panel, Panel::Viewport | Panel::Script)) {
            tabs.push(tab(format!("document:{panel:?}"), panel == active, crate::godot::picture(panel.icon()), panel.label().into(), false, cx).child(close(format!("document:close:{panel:?}"), cx).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.update_layout(cx, |layout| layout.toggle(panel));
            }))).on_click(cx.listener(move |this, _, _, cx| this.update_layout(cx, |layout| layout.activate(panel)))));
        }
        let together = panels.contains(&Panel::Viewport) && panels.contains(&Panel::Script);
        let apart = self.layout.dock.as_ref().is_some_and(|dock| dock.contains(Panel::Viewport) && dock.contains(Panel::Script)) && !together;
        let beside = (together || apart && panels.contains(&Panel::Script)).then(|| {
            theme::icon_control("Panels2Alt", apart)
                .size(theme::tall(24.))
                .id("documents-beside")
                .relative()
                .children(self.point_of("documents:beside".into(), cx))
                .tooltip(theme::hint(if apart { "Remettre le code parmi les onglets" } else { "Mettre le code à côté de la vue" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let placement = if together { crate::layout::Placement::After(crate::layout::Axis::Horizontal) } else { crate::layout::Placement::Tab };
                    this.update_layout(cx, |layout| layout.move_panel(Panel::Script, Panel::Viewport, placement));
                }))
        });
        // The document that opens comes in sight, once: the row still scrolls by hand.
        let (scroll, seen) = &self.workspace_controls.documents[usize::from(!panels.contains(&Panel::Viewport))];
        if seen.replace(current) != current
            && let Some(current) = current
        {
            scroll.scroll_to_item(current);
        }
        div()
            .id(("document-tabs", active as usize))
            .flex()
            .flex_none()
            .items_end()
            .gap(px(2.))
            .w_full()
            .h(theme::tall(34.))
            .px_1()
            .bg(rgb(palette.chrome))
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(div().id(("document-tab-row", active as usize)).flex().flex_1().min_w_0().items_end().gap(px(2.)).overflow_x_scroll().track_scroll(scroll).children(tabs))
            .children(beside)
    }

    /// The four parts of the selected node, over its column.
    pub(crate) fn object_tabs(&self, active: Panel, panels: &[Panel], cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let signals = active == Panel::Inspector && self.godot.signals;
        let mut entries: Vec<(&'static str, &'static str, Panel, bool)> = Vec::new();
        for panel in panels {
            match panel {
                Panel::Inspector => entries.extend([("Propriétés", Panel::Inspector.icon(), Panel::Inspector, false), ("Signaux", "Signals", Panel::Inspector, true)]),
                Panel::Script => entries.push(("Code", "Script", Panel::Script, false)),
                Panel::Animation => entries.push(("Animations", "Animation", Panel::Animation, false)),
                other => entries.push((other.label(), other.icon(), *other, false)),
            }
        }
        let current = entries.iter().position(|(_, _, panel, on_signals)| *panel == active && *on_signals == signals);
        let tabs = entries.into_iter().map(|(label, icon, panel, on_signals)| {
            let chosen = panel == active && on_signals == signals;
            div()
                .id(label)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(theme::tall(28.))
                .px_2()
                .rounded(crate::theme::medium())
                .cursor_pointer()
                .text_size(theme::text(12.))
                .text_color(rgb(if chosen { palette.text } else { palette.muted }))
                .when(chosen, |tab| tab.bg(rgb(palette.selected)))
                .hover(|style| style.bg(rgb(palette.hover)))
                .children(self.point_of(format!("object:{label}"), cx))
                .child(crate::godot::picture(icon))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.godot.signals = on_signals;
                    if on_signals {
                        this.signal_picker.get_or_insert_default();
                    }
                    this.update_layout(cx, |layout| layout.activate(panel));
                    // Its keys go to the text, and out of it.
                    this.script.editing = panel == Panel::Script && this.script.open.is_some();
                    cx.notify();
                }))
                .into_any_element()
        }).collect();
        div().flex().flex_none().items_center().h(theme::tall(34.)).px_1().w_full().bg(rgb(palette.chrome)).child(self.strip(crate::workspaces::strip_name("object", panels), current, (4., 7.), tabs, cx))
    }
}

/// Godot's icon for a file.
pub(crate) fn file_picture(name: &str) -> Div {
    crate::godot::picture(icons::file(name, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_sounds_and_models_are_not_text() {
        for name in ["a.PNG", "b.glb", "c.res"] {
            assert!(!is_text(Path::new(name)), "{name}");
        }
        for name in ["project.godot", "stage.tscn", "README.md", "LICENSE", "data.json", "x.import"] {
            assert!(is_text(Path::new(name)), "{name}");
        }
    }
}
