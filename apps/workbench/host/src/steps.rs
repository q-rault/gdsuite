//! The history of the scene and of the settings of the project, as Godot's
//! History dock shows it. A click on a line goes back or forward to it, one
//! step at a time, as undo and redo would.

use crate::layout::Panel;
use crate::{Workbench, theme};
use gpui::{AnyElement, Context, Div, FontWeight, MouseButton, SharedString, div, prelude::*, rgb};

/// What a click in the list asked for: how many edits to keep done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Goal {
    project: bool,
    done: usize,
    /// Where the last step started: a step that leads nowhere ends the trip.
    left: Option<usize>,
}

impl Workbench {
    fn steps_done(&self, project: bool) -> usize {
        if project { self.project.steps().1 } else { self.document.history_place().0 }
    }

    pub(crate) fn go_to_step(&mut self, project: bool, done: usize) {
        self.goal = Some(Goal { project, done, left: None });
        self.seek_step();
    }

    /// One more step to the line that was clicked, once Godot is done with the last one.
    pub(crate) fn seek_step(&mut self) {
        let Some(goal) = self.goal else { return };
        if self.busy() || self.project.waiting() || self.properties.pending_edit.is_some() {
            return;
        }
        let now = self.steps_done(goal.project);
        if now == goal.done || goal.left == Some(now) {
            self.goal = None;
            return;
        }
        self.goal = Some(Goal { left: Some(now), ..goal });
        if goal.project {
            self.project_history(goal.done > now);
        } else {
            self.history(goal.done > now);
        }
    }

    pub(crate) fn history_panel(&self, cx: &mut Context<Self>) -> Div {
        let (scene, scene_done) = self.document.steps();
        let (project, project_done) = self.project.steps();
        let mut rows: Vec<AnyElement> = Vec::new();
        if !project.is_empty() {
            rows.push(title("Scène").into_any_element());
        }
        rows.extend(self.step_rows(false, scene, scene_done, cx));
        if !project.is_empty() {
            rows.push(title("Réglages du projet").into_any_element());
            rows.extend(self.step_rows(true, project, project_done, cx));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(theme::surface(true)))
            .child(self.pane_header(Panel::History, "", None, cx))
            .child(div().id("history").flex_1().min_h_0().overflow_y_scroll().p_1().flex().flex_col().children(rows))
    }

    /// The last edit first, as in Godot, down to the scene as it was opened.
    fn step_rows(&self, project: bool, labels: Vec<String>, done: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let palette = theme::get();
        let place = if project { "project" } else { "scene" };
        let mut lines = vec!["Le début".to_owned()];
        lines.extend(labels);
        lines
            .into_iter()
            .enumerate()
            .rev()
            .map(|(index, label)| {
                let now = index == done;
                div()
                    .id(SharedString::from(format!("step-{place}-{index}")))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(theme::tall(24.))
                    .px_2()
                    .rounded(theme::small())
                    .cursor_pointer()
                    // What was undone is dimmed.
                    .text_color(rgb(if index > done { palette.disabled } else { palette.text }))
                    .when(now, |row| row.bg(rgb(palette.selected)).font_weight(FontWeight::SEMIBOLD))
                    .when(!now, |row| row.hover(|style| style.bg(rgb(palette.hover))))
                    .children(self.point_of(format!("step:{place}:{index}"), cx))
                    .child(div().min_w_0().truncate().child(label))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        this.go_to_step(project, index);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }
}

fn title(label: &'static str) -> Div {
    div().flex_none().px_2().pt_2().pb_1().text_size(theme::text(11.)).text_color(rgb(theme::get().muted)).child(label)
}
