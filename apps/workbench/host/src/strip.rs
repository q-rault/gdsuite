//! A row of tabs, of menus or of results that may be wider than its place. As
//! in Godot's TabBar, two arrows then show at its end, and the wheel moves it
//! too. A row that fits has no arrows.

use crate::{Workbench, theme};
use gpui::{AnyElement, Context, Div, MouseButton, Pixels, ScrollHandle, SharedString, canvas, div, point, prelude::*, px};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Every row that was drawn, by its name.
pub(crate) type Strips = RefCell<HashMap<String, Rc<Strip>>>;

/// What a row keeps between two frames.
#[derive(Default)]
pub(crate) struct Strip {
    scroll: ScrollHandle,
    /// The entry that last came in sight on its own: the row still scrolls by hand.
    seen: Cell<Option<usize>>,
    arrows: Cell<bool>,
    /// Its place in the last frame.
    room: Cell<Pixels>,
}

const ARROW: f32 = 18.;
/// Less than this is a line between two entries, or a rounding.
const SLIVER: Pixels = px(1.);

/// How much a click on an arrow moves a row: the next entry that is not whole
/// on this side comes in sight. One that is wider than the row shows its near
/// end first, then the rest of it. Entries and row are their left and their right.
fn step(view: (Pixels, Pixels), entries: impl DoubleEndedIterator<Item = (Pixels, Pixels)>, forward: bool) -> Option<Pixels> {
    // What it lacks on this side, and the room it has on the other one.
    let sides = |(left, right): (Pixels, Pixels)| if forward { (right - view.1, left - view.0) } else { (view.0 - left, view.1 - right) };
    let mut cut = entries.filter(|(left, right)| *right - *left > px(4.)).map(sides).filter(|(past, _)| *past > SLIVER);
    let (past, room) = if forward { cut.next() } else { cut.next_back() }?;
    let by = past.min(if room > SLIVER { room } else { view.1 - view.0 });
    Some(if forward { -by } else { by })
}

impl Strip {
    fn step(&self, forward: bool) -> Option<Pixels> {
        let (view, moved) = (self.scroll.bounds(), self.scroll.offset().x);
        let entries = (0..self.scroll.children_count()).filter_map(|index| self.scroll.bounds_for_item(index));
        step((view.left(), view.right()), entries.map(|entry| (entry.left() + moved, entry.right() + moved)).collect::<Vec<_>>().into_iter(), forward)
    }
}

impl Workbench {
    /// `entries` on one row. The one at `current` comes in sight when it changes,
    /// or when the row gets narrower.
    /// Each has this `margin` around its text: when the last one lacks only
    /// that, nothing is cut, and the row needs no arrows.
    pub(crate) fn strip(&self, name: impl Into<String>, current: Option<usize>, (gap, margin): (f32, f32), entries: Vec<AnyElement>, cx: &mut Context<Self>) -> Div {
        let name = name.into();
        let strip = Rc::clone(self.workspace_controls.strips.borrow_mut().entry(name.clone()).or_default());
        if strip.seen.replace(current) != current
            && let Some(current) = current
        {
            strip.scroll.scroll_to_item(current);
        }
        let shown = strip.arrows.get();
        let arrow = |forward: bool, cx: &mut Context<Self>| {
            let (icon, side, hint) = if forward { ("GuiScrollArrowRight", "right", "Voir la suite") } else { ("GuiScrollArrowLeft", "left", "Voir le début") };
            let (id, strip) = (format!("strip:{name}:{side}"), Rc::clone(&strip));
            theme::icon_action(icon, strip.step(forward).is_some())
                .id(SharedString::from(id.clone()))
                .relative()
                .w(px(ARROW))
                .children(self.point_of(id, cx))
                .tooltip(theme::hint(hint))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(by) = strip.step(forward) {
                            let moved = strip.scroll.offset();
                            strip.scroll.set_offset(point(moved.x + by, moved.y));
                        }
                        cx.notify();
                    }),
                )
        };
        let arrows = shown.then(|| [arrow(false, cx), arrow(true, cx)]);
        let entity = cx.entity();
        let measured = Rc::clone(&strip);
        div()
            .relative()
            .flex()
            .flex_initial()
            .min_w_0()
            .items_center()
            .child(
                div()
                    .id(SharedString::from(format!("strip-{name}")))
                    .flex()
                    .flex_initial()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(gap))
                    .overflow_x_scroll()
                    .track_scroll(&strip.scroll)
                    .children(entries),
            )
            .children(arrows.into_iter().flatten())
            // Whether all of it fits is known once it is laid out.
            .child(
                canvas(
                    move |room, _, cx| {
                        let whole = measured.scroll.bounds().size.width + measured.scroll.max_offset().x;
                        let needed = whole > room.size.width + px(margin);
                        let narrower = needed && room.size.width + SLIVER < measured.room.replace(room.size.width);
                        // The arrows take some room too.
                        if measured.arrows.replace(needed) != needed || narrower {
                            // The current entry comes back in sight.
                            measured.seen.set(None);
                            cx.defer(move |cx| entity.update(cx, |_, cx| cx.notify()));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clicks until the arrow does nothing, and gives where each entry was whole or filled the row.
    fn seen(widths: &[f32], view: f32, forward: bool) -> Vec<usize> {
        let whole: f32 = widths.iter().sum();
        let mut moved = if forward { 0. } else { view - whole };
        let mut seen = Vec::new();
        for _ in 0..50 {
            let entries: Vec<_> = widths
                .iter()
                .scan(moved, |left, width| {
                    let entry = (px(*left), px(*left + width));
                    *left += width;
                    Some(entry)
                })
                .collect();
            for (index, (left, right)) in entries.iter().enumerate() {
                if *left >= px(-1.) && *right <= px(view + 1.) || *left <= px(1.) && *right >= px(view - 1.) {
                    seen.push(index);
                }
            }
            let Some(by) = step((px(0.), px(view)), entries.into_iter(), forward) else {
                seen.sort_unstable();
                seen.dedup();
                return seen;
            };
            moved = (moved + f32::from(by)).clamp(view - whole, 0.);
        }
        panic!("the arrow stalls at {moved}");
    }

    #[test]
    fn the_arrows_go_to_both_ends() {
        for widths in [&[100.; 5][..], &[100., 900., 100.], &[900., 100.], &[100., 260., 251., 100.]] {
            let all: Vec<_> = (0..widths.len()).collect();
            assert_eq!(seen(widths, 250., true), all, "{widths:?} to the right");
            assert_eq!(seen(widths, 250., false), all, "{widths:?} to the left");
        }
    }
}
