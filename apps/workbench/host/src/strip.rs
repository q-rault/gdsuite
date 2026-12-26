//! A row of tabs, of menus or of results that may be wider than its place. As
//! in Godot's TabBar, two arrows then show at its end, and the wheel moves it
//! too. A row that fits has no arrows.

use crate::{Workbench, theme};
use gpui::{AnyElement, Context, Div, MouseButton, Pixels, ScrollHandle, SharedString, canvas, div, prelude::*, px};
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
}

const ARROW: f32 = 18.;
/// Less than this is a line between two entries, or a rounding.
const SLIVER: Pixels = px(1.);

impl Strip {
    /// The next entry that is not whole on this side.
    fn next(&self, forward: bool) -> Option<usize> {
        let (view, moved) = (self.scroll.bounds(), self.scroll.offset().x);
        let mut entries = (0..self.scroll.children_count()).filter(|index| {
            self.scroll.bounds_for_item(*index).is_some_and(|entry| {
                let past = if forward { entry.right() + moved - view.right() } else { view.left() - entry.left() - moved };
                past > SLIVER && entry.size.width > px(4.)
            })
        });
        if forward { entries.next() } else { entries.last() }
    }
}

impl Workbench {
    /// `entries` on one row. The one at `current` comes in sight when it changes.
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
            theme::icon_action(icon, strip.next(forward).is_some())
                .id(SharedString::from(id.clone()))
                .relative()
                .w(px(ARROW))
                .children(self.point_of(id, cx))
                .tooltip(theme::hint(hint))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(next) = strip.next(forward) {
                            strip.scroll.scroll_to_item(next);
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
                        if measured.arrows.replace(needed) != needed {
                            // The arrows take some room: the current entry comes back in sight.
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
