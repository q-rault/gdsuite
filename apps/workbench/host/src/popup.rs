//! The menus that open under the pointer. A menu stays inside its panel when
//! it fits there. Otherwise it goes over the others, as Godot's do, but never
//! out of the window: there it scrolls. The 3D view is a native layer, so it
//! gets a hole under the menu.

use crate::dimmed::Cover;
use crate::{Workbench, icons, theme};
use gpui::{Bounds, Context, Deferred, Div, MouseButton, Pixels, Point, Stateful, Window, deferred, div, prelude::*, px, rgb};

/// An entry: its words, its keys, and what it does unless it is dimmed.
pub(crate) struct Entry<C> {
    pub(crate) label: String,
    pub(crate) keys: Option<String>,
    pub(crate) choice: Option<C>,
    pub(crate) checked: bool,
    /// It opens another menu in place of this one.
    pub(crate) more: bool,
    /// A line over it.
    pub(crate) line: bool,
}

impl<C> Default for Entry<C> {
    fn default() -> Self {
        Self { label: String::new(), keys: None, choice: None, checked: false, more: false, line: false }
    }
}

impl<C> Entry<C> {
    pub(crate) fn new(label: &str, choice: C) -> Self {
        Self { label: label.into(), choice: Some(choice), ..Default::default() }
    }

    pub(crate) fn when(mut self, enabled: bool) -> Self {
        if !enabled {
            self.choice = None;
        }
        self
    }
}

const WIDTH: f32 = 270.;
const ROW: f32 = 26.;
const LINE: f32 = 7.;
/// A label can make its menu this much wider than most.
const WIDER: f32 = 1.25;

/// The room of a menu along one axis, and where it starts: its pane when it fits there.
fn room(pointer: Pixels, size: f32, pane: (Pixels, Pixels), all: (Pixels, Pixels)) -> (Pixels, Pixels, Pixels) {
    let (start, length) = if pane.1 >= px(size) { pane } else { all };
    (start, length, (pointer - start).min(length - px(size)).max(px(0.)))
}

impl Workbench {
    /// Places a menu at the pointer. Its width follows its longest label, from
    /// `width`. The parent of what this returns fills `pane`.
    pub(crate) fn floating_menu(&self, at: Point<Pixels>, pane: Bounds<Pixels>, width: f32, height: f32, menu: Stateful<Div>, cx: &mut Context<Self>) -> Deferred {
        let all = self.workspace_controls.body.get();
        let (left, across, _) = room(at.x, width * WIDER, (pane.left(), pane.size.width), (all.left(), all.size.width));
        let (top, down, y) = room(at.y, height, (pane.top(), pane.size.height), (all.top(), all.size.height));
        // Drawn last, so that no panel cuts it.
        deferred(
            div()
                .absolute()
                .left(left - pane.left())
                .top(top + y - pane.top())
                .w(across)
                .flex()
                // This gives way when the menu needs more than what is left after the pointer.
                .child(div().flex_shrink(1.).min_w_0().flex_basis((at.x - left).max(px(0.))))
                .child(menu.relative().flex_none().min_w(px(width)).max_w_full().max_h(down).overflow_y_scroll().child(self.cover(Cover::Menu, cx))),
        )
    }

    /// The menu `id` at the pointer.
    #[expect(clippy::too_many_arguments, reason = "each caller gives all of them")]
    pub(crate) fn popup<C: Clone + 'static>(
        &self,
        id: &'static str,
        at: Point<Pixels>,
        pane: Bounds<Pixels>,
        entries: Vec<Entry<C>>,
        run: fn(&mut Self, C, &mut Window, &mut Context<Self>),
        more: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Deferred {
        let palette = theme::get();
        let lines = entries.iter().filter(|entry| entry.line).count();
        let height = entries.len() as f32 * theme::scaled(ROW) + lines as f32 * LINE + 10.;
        let marks = entries.iter().any(|entry| entry.checked);
        let mut rows = Vec::new();
        for entry in entries {
            if entry.line {
                rows.push(div().flex_none().h(px(1.)).my(px(3.)).bg(rgb(palette.border)).into_any_element());
            }
            let enabled = entry.choice.is_some();
            let choice = entry.choice;
            let color = if enabled { palette.text } else { palette.disabled };
            rows.push(
                div()
                    .id(format!("{id}-entry-{}", entry.label))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .h(theme::tall(ROW))
                    .px_2()
                    .rounded(crate::theme::small())
                    .text_color(rgb(color))
                    .when(enabled, |row| row.cursor_pointer().hover(|style| style.bg(rgb(palette.hover))))
                    .children(self.point_of(format!("{id}:menu:{}", entry.label), cx))
                    .children(marks.then(|| div().flex_none().size(px(16.)).children(entry.checked.then(|| theme::icon(icons::CHECK, color)))))
                    .child(div().flex_auto().min_w_0().truncate().child(entry.label))
                    .children(entry.keys.map(|keys| div().flex_none().text_color(rgb(palette.muted)).child(keys)))
                    .children(entry.more.then(|| theme::icon("GuiTreeArrowRight", color).size(px(12.))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if let Some(choice) = choice.clone() {
                                run(this, choice, window, cx);
                            }
                            cx.notify();
                        }),
                    )
                    .into_any_element(),
            );
        }
        let menu = div()
            .id(id)
            .children(self.point_of(format!("floating:{id}"), cx))
            .p(px(4.))
            .flex()
            .flex_col()
            .occlude()
            .bg(rgb(palette.field))
            .border_1()
            .border_color(rgb(palette.border))
            .rounded(crate::theme::medium())
            .shadow_md()
            .text_size(theme::text(13.))
            .children(rows);
        self.floating_menu(at, pane, theme::wide(WIDTH), height, more(menu), cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_leaves_its_pane_only_when_it_does_not_fit() {
        let room = |pointer: f32, size: f32, pane: (f32, f32)| {
            let (start, length, at) = room(px(pointer), size, (px(pane.0), px(pane.1)), (px(10.), px(800.)));
            [start, length, at].map(f32::from)
        };
        // Room after the pointer: the menu opens at the pointer.
        assert_eq!(room(130., 50., (100., 300.)), [100., 300., 30.]);
        // Too close to the end: it moves back to end at the pane's edge.
        assert_eq!(room(390., 50., (100., 300.)), [100., 300., 250.]);
        // A pane smaller than the menu: it goes over the other ones, inside the window.
        assert_eq!(room(120., 50., (100., 30.)), [10., 800., 110.]);
        assert_eq!(room(790., 50., (780., 30.)), [10., 800., 750.]);
        // A window smaller than the menu: it starts at its start, and scrolls.
        assert_eq!(room(120., 900., (100., 30.)), [10., 800., 0.]);
    }
}
