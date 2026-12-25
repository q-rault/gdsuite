//! The small drawing of a preset: its panels, with its style and its colors,
//! so that it can be recognized before it is chosen. It is drawn from the same
//! data as the window, and cannot show something else.

use crate::commands::{Look, ProfileId};
use crate::layout::{Axis, Dock, Panel, spaces};
use crate::theme::{self, Palette, Style, Tab};
use gpui::{Div, div, prelude::*, px, relative, rgb};

/// The size of a drawing, in points.
pub const SIZE: (f32, f32) = (110., 69.);

/// A window in this look.
pub fn window(look: &Look, dock: Option<&Dock>) -> Div {
    let drawing = Drawing { look, palette: look.colors.palette(theme::dark()), style: look.style.style() };
    div()
        .w(px(SIZE.0))
        .h(px(SIZE.1))
        .flex_none()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(rgb(drawing.palette.window))
        .child(drawing.bar())
        .child(div().flex_1().min_h_0().p(px(drawing.gap())).children(dock.map(|dock| drawing.dock(dock))))
}

/// A line of text, as wide as this share of its parent.
fn line(share: f32, color: u32) -> Div {
    div().w(relative(share)).h(px(2.)).flex_none().rounded_full().bg(rgb(color))
}

struct Drawing<'a> {
    look: &'a Look,
    palette: &'static Palette,
    style: &'static Style,
}

impl Drawing<'_> {
    fn gap(&self) -> f32 {
        (self.style.gap / 3.).max(1.)
    }

    /// The title bar: the menus of Godot in its middle, or the workspaces.
    fn bar(&self) -> Div {
        let marks = if self.look.interface == ProfileId::Godot { 4 } else { spaces(self.look.interface).len() };
        let mark = |index: usize| {
            let active = index == 0;
            div().w(px(if active { 9. } else { 6. })).h(px(2.)).rounded_full().bg(rgb(if active { self.palette.accent } else { self.palette.muted }))
        };
        let dots = (0..3).map(|_| div().size(px(2.)).rounded_full().bg(rgb(self.palette.disabled)));
        div()
            .flex_none()
            .w_full()
            .h(px(7.))
            .px(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(self.palette.bar))
            .child(div().flex().gap(px(1.5)).children(dots))
            .children((marks > 1).then(|| div().flex().gap(px(2.)).children((0..marks).map(mark))))
            .child(div().w(px(8.)))
    }

    fn dock(&self, dock: &Dock) -> Div {
        match dock {
            Dock::Tabs { panels, active } => self.area(*active, panels),
            Dock::Split { axis, fraction, first, second, .. } => {
                let part = |share: f32, dock: &Dock| div().min_w_0().min_h_0().overflow_hidden().flex_basis(px(0.)).flex_grow(share).child(self.dock(dock));
                div()
                    .size_full()
                    .flex()
                    .when(*axis == Axis::Vertical, |split| split.flex_col())
                    .gap(px(self.gap()))
                    .child(part(*fraction, first))
                    .child(part(1. - fraction, second))
            }
        }
    }

    /// A panel, its header or its tabs, then what makes it recognizable.
    fn area(&self, active: Panel, panels: &[Panel]) -> Div {
        let palette = self.palette;
        let flush = self.style.flush && active.sidebar();
        let main = panels.iter().any(|panel| panel.center());
        // Documents has one tab for each file, Godot one for each dock.
        let tabs = match self.look.interface {
            id if id.documents() && main => 3,
            ProfileId::Godot => panels.len().max(2),
            _ => panels.len(),
        };
        let tab = |index: usize| {
            let chosen = index == 0;
            div()
                .w(px(9.))
                .h(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .when(chosen, |tab| match self.style.tab {
                    Tab::Pill => tab.rounded(px(1.5)).bg(rgb(palette.selected)),
                    Tab::Folder => tab.rounded_t(px(1.5)).bg(rgb(palette.panel)),
                })
                .child(line(0.6, if chosen { palette.text } else { palette.disabled }))
        };
        let head = div()
            .flex_none()
            .w_full()
            .h(px(6.))
            .px(px(3.))
            .flex()
            .items_end()
            .gap(px(1.))
            .bg(rgb(if flush { palette.window } else { palette.chrome }))
            .map(|head| if tabs > 1 { head.children((0..tabs).map(tab)) } else { head.items_center().child(line(0.3, palette.muted)) });
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px((self.style.panel / 2.5).max(1.)))
            .bg(rgb(if flush { palette.window } else { palette.panel }))
            .when(self.style.card && !flush, |panel| panel.border_1().border_color(rgb(palette.border)))
            .child(head)
            .child(self.content(active).flex_1().min_h_0().w_full().overflow_hidden())
    }

    fn content(&self, panel: Panel) -> Div {
        let palette = self.palette;
        let rows = || div().flex().flex_col().gap(px(2.)).p(px(3.));
        match panel {
            // The same view in every look, as in the window.
            Panel::Viewport => div()
                .flex()
                .flex_col()
                .relative()
                .child(div().w_full().flex_1().bg(rgb(0x55606e)))
                .child(div().w_full().flex_1().bg(rgb(0x3a3f45)))
                .child(div().absolute().inset_0().flex().items_center().justify_center().child(div().size(px(9.)).rounded(px(1.)).bg(rgb(0x9fb4cc)))),
            Panel::Scene | Panel::Files => rows().children([(0., 0.6), (4., 0.5), (8., 0.4), (4., 0.55), (4., 0.35)].into_iter().enumerate().map(|(index, (indent, share))| {
                let chosen = index == 1 && panel == Panel::Scene;
                div().w_full().flex_none().pl(px(indent)).when(chosen, |row| row.rounded(px(1.)).bg(rgb(palette.selected))).child(line(share, if chosen { palette.text } else { palette.muted }))
            })),
            Panel::Script | Panel::Shader => {
                let [red, green, blue] = palette.axes;
                rows().bg(rgb(palette.code)).children([(0., 0.5, red), (4., 0.6, palette.text), (4., 0.45, blue), (8., 0.4, green), (0., 0.3, red), (4., 0.55, palette.text), (4., 0.35, palette.muted)].map(|(indent, share, color)| div().w_full().flex_none().pl(px(indent)).child(line(share, color))))
            }
            Panel::Inspector => rows().children((0..5).map(|_| {
                div().w_full().flex_none().flex().items_center().gap(px(2.)).child(line(0.35, palette.muted)).child(div().flex_1().h(px(4.)).rounded(px(1.)).bg(rgb(palette.field)))
            })),
            _ => rows().children([0.7, 0.45, 0.6].map(|share| line(share, palette.muted))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;

    #[test]
    fn every_preset_has_its_own_drawing() {
        let layout = Layout::open(None);
        let drawn = ProfileId::ALL.map(|id| {
            let look = Look::of(id);
            let dock = layout.sketch(&look);
            window(&look, dock.as_ref());
            (dock, look.style, look.colors)
        });
        for (index, one) in drawn.iter().enumerate() {
            assert!(!drawn[index + 1..].contains(one), "{:?} looks like another preset", ProfileId::ALL[index]);
        }
    }

    #[test]
    fn linear_has_a_sidebar_then_one_card_of_tabs() {
        let look = Look::of(ProfileId::Linear);
        let Some(Dock::Split { first, second, .. }) = Layout::open(None).sketch(&look) else { panic!("no split") };
        assert_eq!(first.area(Panel::Scene), [Panel::Scene, Panel::Files]);
        assert_eq!(second.area(Panel::Viewport), [Panel::Viewport, Panel::Script]);
        assert!(look.interface.documents() && look.style.style().flush);
        assert!(!ProfileId::ALL.into_iter().filter(|id| *id != ProfileId::Linear).any(|id| look.is(id)));
    }
}
