//! The Débogueur panel: why the game stopped, the call stack, the variables of
//! the chosen call and the breakpoints of the project.

use super::{Debugger, Row, View};
use crate::commands::Command;
use crate::layout::Panel;
use crate::{Workbench, icons, theme};
use gpui::{Context, Div, MouseButton, Stateful, Window, div, prelude::*, px, rgb, uniform_list};

const ROW: f32 = 22.;
/// The width that shows the name of the last column.
const LEAST: f32 = 96.;

impl Debugger {
    /// Why the game stopped, in one line.
    pub(crate) fn reason(&self) -> Option<String> {
        let stop = self.stops.last()?;
        Some(match stop.reason.as_str() {
            "" | "Breakpoint" => "Le jeu est arrêté.".into(),
            error => format!("Le jeu est arrêté sur une erreur : {error}"),
        })
    }

    fn state(&self) -> (String, u32) {
        let palette = theme::get();
        match self.reason() {
            Some(reason) => {
                let error = self.stops.last().is_some_and(|stop| !matches!(stop.reason.as_str(), "" | "Breakpoint"));
                let others = match self.stops.len() {
                    1 => String::new(),
                    count => format!(" ({} autres fils arrêtés)", count - 1),
                };
                (reason + &others, if error { palette.error } else { palette.warning })
            }
            None if self.connected => ("Le jeu tourne.".into(), palette.muted),
            None => ("Aucun jeu lancé.".into(), palette.muted),
        }
    }
}

pub(super) fn title(text: &str) -> Div {
    div().flex_none().px_2().h(theme::tall(ROW)).flex().items_center().text_size(theme::text(11.)).text_color(rgb(theme::get().muted)).child(text.to_owned())
}

pub(super) fn column() -> Div {
    div().h_full().min_w_0().flex().flex_col().overflow_hidden()
}

impl Workbench {
    /// Keeps where a control is, for the tests.
    pub(super) fn debug_point(&self, name: String, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.verify.is_some().then(|| {
            let entity = cx.entity();
            crate::workspaces::hit_box(move |hitbox, cx| {
                entity.update(cx, |this, _| {
                    let point = this.test.mark(name.clone(), hitbox);
                    this.properties.verify_points.insert(name.clone(), point);
                });
            })
        })
    }

    fn debug_button(&self, icon: &str, label: &str, command: Command, cx: &mut Context<Self>) -> Stateful<Div> {
        theme::icon_action(icon, self.debugger.can_run(command))
            .relative()
            .id(format!("{command:?}"))
            .tooltip(theme::hint(self.tip(label, command)))
            .children(self.debug_point(format!("debug:{command:?}"), cx))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| this.run_command(command, window, cx)))
    }

    /// The button of the status bar. It tells that a game is stopped.
    pub(crate) fn debugger_button(&self, cx: &mut Context<Self>) -> Div {
        let shown = self.panel_shown(Panel::Debugger);
        theme::control(if self.debugger.stopped() { "Débogueur · arrêté" } else { "Débogueur" }, shown)
            .flex_none()
            .h(theme::tall(23.))
            .text_size(theme::text(11.))
            .relative()
            .children(self.point_of("status:Debugger".into(), cx))
            .when(self.debugger.stopped(), |button| button.text_color(rgb(theme::get().warning)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.toggle_panel(Panel::Debugger, cx)))
    }

    pub(crate) fn debugger_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let debugger = &self.debugger;
        let go = if debugger.stopped() {
            self.debug_button(icons::DEBUG_CONTINUE, "Continuer", Command::DebugContinue, cx)
        } else {
            self.debug_button(icons::PAUSE, "Mettre le jeu en pause", Command::DebugPause, cx)
        };
        let steps = theme::tool_group()
            .child(go)
            .child(self.debug_button(icons::DEBUG_OVER, "Avancer d’une ligne", Command::DebugStepOver, cx))
            .child(self.debug_button(icons::DEBUG_INTO, "Entrer dans la fonction", Command::DebugStepInto, cx))
            .child(self.debug_button(icons::DEBUG_OUT, "Sortir de la fonction", Command::DebugStepOut, cx));
        let skip = if debugger.skip { icons::SKIP_BREAKPOINTS } else { icons::USE_BREAKPOINTS };
        let options = theme::tool_group().child(
            theme::icon_control(skip, debugger.skip)
                .relative()
                .id("skip-breakpoints")
                .tooltip(theme::hint("Ignorer les points d’arrêt"))
                .children(self.debug_point("debug:skip".into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.skip_breakpoints();
                        cx.notify();
                    }),
                ),
        );
        let (state, color) = debugger.state();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.field))
            .child(self.pane_header(Panel::Debugger, "", Some([steps, options.child(self.launch_controls(cx))]), cx))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .child(self.debugger_views(cx))
                    .child(div().min_w_0().truncate().text_size(theme::text(12.)).text_color(rgb(color)).child(state)),
            )
            .child(match debugger.view {
                View::Stop => self.stop_view(cx),
                View::Game => self.game_view(cx),
                View::Profiler => self.profiler_view(cx),
            })
    }

    fn stop_view(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let variables = column()
            .flex_1()
            .border_l_1()
            .border_r_1()
            .border_color(rgb(palette.border))
            .child(title("Variables"))
            .child(self.variable_rows(cx))
            .child(self.expression_field(cx));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(column().w(gpui::relative(0.28)).child(title("Pile d’appels")).child(self.stack_rows(cx)))
            .child(variables)
            .child(column().w(gpui::relative(0.24)).min_w(theme::tall(LEAST)).child(title("Points d’arrêt")).child(self.breakpoint_rows(cx)))
    }

    fn stack_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::get();
        div().id("debug-stack").flex_1().min_h_0().overflow_y_scroll().children(self.debugger.frames.iter().enumerate().map(|(index, frame)| {
            let file = frame.file.rsplit('/').next().unwrap_or(&frame.file);
            row(index == self.debugger.frame)
                .id(("frame", index))
                .relative()
                .px_2()
                .gap_2()
                .tooltip(theme::hint(format!("{}, ligne {}", frame.file, frame.line)))
                .children(self.debug_point(format!("debug:frame:{index}"), cx))
                .child(div().flex_none().child(frame.function.clone()))
                .child(div().min_w_0().truncate().text_color(rgb(palette.muted)).child(format!("{file}:{}", frame.line)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.debugger.choose_frame(index);
                        this.show_frame(cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        }))
    }

    fn variable_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.debugger.rows().0;
        uniform_list(
            "debug-variables",
            rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _: &mut Window, cx| rows[range].iter().map(|row| this.variable_row(row, cx)).collect()),
        )
        .track_scroll(&self.debugger.scroll)
        .flex_1()
        .min_h_0()
        .w_full()
    }

    pub(super) fn variable_row(&self, line: &Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let (path, opens) = (line.path.clone(), line.opens);
        let long = format!("{} {}", line.name, line.text).chars().count() > 40;
        row(false)
            .w_full()
            .relative()
            .id(gpui::SharedString::from(path.clone()))
            .pl(px(6. + 14. * line.depth as f32))
            .pr_2()
            .gap_1()
            .when(long, |row| row.tooltip(theme::hint(format!("{} = {}", line.name, line.text))))
            .children(self.debug_point(format!("debug:row:{path}"), cx))
            .child(div().w(px(12.)).flex_none().when(line.opens, |fold| fold.child(theme::fold_arrow(line.open))))
            .child(div().flex_none().when(line.depth == 0, |name| name.text_color(rgb(palette.muted))).child(line.name.clone()))
            .child(self.typed_value(line).unwrap_or_else(|| {
                div()
                    .min_w_0()
                    .truncate()
                    .when(line.depth > 0, |text| text.font_family("Menlo").text_size(theme::text(11.)))
                    .text_color(rgb(palette.accent_text))
                    .child(line.text.clone())
            }))
            .when_some(line.field.clone(), |row, (object, key)| {
                row.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.edit_game_property(object, &key);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
            })
            .when(opens, |row| {
                row.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if !this.debugger.open.remove(&path) {
                            this.debugger.open.insert(path.clone());
                        }
                        this.debugger.ask_objects();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
            })
    }

    fn breakpoint_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::get();
        let all: Vec<_> = self.debugger.breakpoints.all().map(|(script, line)| (script.to_owned(), line)).collect();
        let empty = all.is_empty().then(|| {
            div().px_2().text_size(theme::text(12.)).text_color(rgb(palette.disabled)).child("Cliquez à gauche d’un numéro de ligne dans le script.")
        });
        div().id("debug-breakpoints").flex_1().min_h_0().overflow_y_scroll().children(empty).children(all.into_iter().enumerate().map(|(index, (script, line))| {
            let file = script.rsplit('/').next().unwrap_or(&script).to_owned();
            let removed = script.clone();
            row(false)
                .id(("breakpoint", index))
                .relative()
                .px_2()
                .gap_1()
                .cursor_pointer()
                .tooltip(theme::hint(format!("{script}, ligne {}", line + 1)))
                .children(self.debug_point(format!("debug:breakpoint:{index}"), cx))
                .child(theme::icon(icons::BREAKPOINT, crate::script::BREAKPOINT).size(px(12.)))
                .child(div().flex_1().min_w_0().truncate().child(format!("{file}:{}", line + 1)))
                .child(
                    theme::icon_quiet(icons::CLOSE)
                        .size(theme::tall(18.))
                        .relative()
                        .id("remove")
                        .tooltip(theme::hint("Retirer ce point d’arrêt"))
                        .children(self.debug_point(format!("debug:remove:{index}"), cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.remove_breakpoint(&removed, line);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.show_script_line(&script, line, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        }))
    }
}

pub(super) fn row(chosen: bool) -> Div {
    let palette = theme::get();
    div()
        .h(theme::tall(ROW))
        .flex_none()
        .flex()
        .items_center()
        .text_size(theme::text(12.))
        .overflow_hidden()
        .when(chosen, |row| row.bg(rgb(palette.selected)))
        .when(!chosen, |row| row.hover(|row| row.bg(rgb(palette.hover))))
}
