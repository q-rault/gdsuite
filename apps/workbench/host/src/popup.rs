//! The menus that open inside a panel, under the pointer. They never leave
//! it: the 3D view is a native layer that would cover them.

use crate::{Workbench, icons, theme};
use gpui::{Bounds, Context, Div, MouseButton, Pixels, Point, Stateful, Window, div, prelude::*, px, rgb};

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

impl Workbench {
    /// The menu `id` at the pointer, inside its panel.
    pub(crate) fn popup<C: Clone + 'static>(
        &self,
        id: &'static str,
        at: Point<Pixels>,
        pane: Bounds<Pixels>,
        entries: Vec<Entry<C>>,
        run: fn(&mut Self, C, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let palette = theme::get();
        let inside = |at: Pixels, start: Pixels, length: Pixels, size: f32| (at - start).min(length - px(size)).max(px(0.));
        let lines = entries.iter().filter(|entry| entry.line).count();
        let height = (entries.len() as f32 * theme::scaled(ROW) + lines as f32 * LINE + 10.).min(f32::from(pane.size.height));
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
                    .child(div().flex_1().min_w_0().truncate().child(entry.label))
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
        div()
            .id(id)
            .children(self.point_of(format!("floating:{id}"), cx))
            .absolute()
            .left(inside(at.x, pane.left(), pane.size.width, theme::wide(WIDTH)))
            .top(inside(at.y, pane.top(), pane.size.height, height))
            .w(px(theme::wide(WIDTH)))
            .max_h(px(height))
            .overflow_y_scroll()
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
            .children(rows)
    }
}
