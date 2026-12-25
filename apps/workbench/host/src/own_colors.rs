//! The colors the user makes: an accent, and what is behind the panels, dark
//! and light. The other roles come from these, and stay readable whatever is
//! chosen. They change in the menu of the looks, in a picker or as text.

use crate::colors::{Palette, contrast, mix};
use crate::inspector::InputTarget;
use crate::value_drag::{self, Part};
use crate::{Workbench, optics, theme};
use gpui::{App, Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, canvas, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(default)]
pub struct Own {
    pub accent: u32,
    pub dark: u32,
    pub light: u32,
}

/// What Workbench has, to start from.
impl Default for Own {
    fn default() -> Self {
        Self { accent: 0x3d7de0, dark: 0x252629, light: 0xffffff }
    }
}

/// The two colors to choose. The ground is the one of the mode in use.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Slot {
    Accent,
    Ground,
}

/// `color` with as little ink as it takes to be read on all of these.
fn readable(color: u32, ink: u32, under: &[u32], least: f32) -> u32 {
    (0..=20).map(|step| mix(color, ink, step as f32 / 20.)).find(|color| under.iter().all(|under| contrast(*color, *under) >= least)).unwrap_or(ink)
}

impl Own {
    pub fn get(&self, slot: Slot, dark: bool) -> u32 {
        match slot {
            Slot::Accent => self.accent,
            Slot::Ground if dark => self.dark,
            Slot::Ground => self.light,
        }
    }

    fn with(mut self, slot: Slot, dark: bool, color: u32) -> Self {
        *match slot {
            Slot::Accent => &mut self.accent,
            Slot::Ground if dark => &mut self.dark,
            Slot::Ground => &mut self.light,
        } = color;
        self
    }

    /// Every role, from the two colors.
    fn derive(&self, dark: bool) -> Palette {
        let (ink, paper) = if dark { (0xffffff, 0x000000) } else { (0x000000, 0xffffff) };
        // Text must stay far from what is behind it: a middle gray moves away.
        let panel = readable(self.get(Slot::Ground, dark), paper, &[ink], if dark { 11. } else { 14. });
        let (window, chrome, field) = if dark { (0.35, 0.14, 0.25) } else { (0.08, 0.03, 0.04) };
        let behind = |share: f32| mix(panel, 0x000000, share);
        let over = |share: f32| mix(panel, ink, share);
        let [control, hover, row, border] = if dark { [0.05, 0.11, 0.17, 0.12] } else { [0.05, 0.1, 0.13, 0.16] }.map(over);
        let (window, chrome, field) = (behind(window), behind(chrome), behind(field));
        let selected = mix(panel, self.accent, if dark { 0.28 } else { 0.18 });
        let places = [panel, chrome, field, window];
        let text = readable(over(0.88), ink, &[panel, chrome, field, control, row, selected], 7.);
        let accent_ink = if contrast(0xffffff, self.accent) >= contrast(0x000000, self.accent) { 0xffffff } else { 0x000000 };
        // Away from its ink, so that the ink can still be read.
        let accent_hover = mix(self.accent, 0xffffff - accent_ink, 0.12);
        let [warning, error, red, green, blue] = if dark { [0xe8c56a, 0xf08a80, 0xf0697d, 0x8fc641, 0x62a4f4] } else { [0x7a4a00, 0xa8201a, 0xb52a42, 0x3f6d00, 0x2458b0] };
        let mark = |color: u32| readable(color, ink, &places, 4.5);
        Palette {
            dark,
            window,
            bar: chrome,
            chrome,
            panel,
            field,
            code: field,
            border,
            divider: window,
            control,
            hover,
            selected,
            row,
            text,
            muted: readable(over(0.6), ink, &places, 4.6),
            disabled: readable(over(0.4), ink, &places, 3.1),
            accent: self.accent,
            accent_hover,
            accent_ink,
            accent_text: readable(self.accent, ink, &[selected, chrome, panel], 4.6),
            warning: mark(warning),
            error: mark(error),
            axes: [mark(red), mark(green), mark(blue)],
        }
    }

    /// The palette lives as long as the app, like those that come with it. A
    /// drag in the picker makes some hundreds of these, of about 100 bytes.
    pub fn palette(self, dark: bool) -> &'static Palette {
        static MADE: LazyLock<Mutex<HashMap<(Own, bool), &'static Palette>>> = LazyLock::new(Default::default);
        MADE.lock().unwrap().entry((self, dark)).or_insert_with(|| Box::leak(Box::new(self.derive(dark))))
    }
}

/// The picker of the menu.
#[derive(Default)]
pub struct OwnPicker {
    open: Option<Slot>,
    drag: Option<Part>,
    /// The last color picked: a gray or a black has no hue of its own.
    picked: [f64; 4],
    parts: Rc<RefCell<HashMap<Part, Bounds<Pixels>>>>,
}

fn channels(color: u32) -> [f64; 4] {
    let [r, g, b] = [16, 8, 0].map(|shift| f64::from(color >> shift & 0xff) / 255.);
    [r, g, b, 1.]
}

fn packed([r, g, b, _]: [f64; 4]) -> u32 {
    [r, g, b].into_iter().fold(0, |color, channel| color << 8 | (channel.clamp(0., 1.) * 255.).round() as u32)
}

impl OwnPicker {
    fn hsva(&self, color: u32) -> [f64; 4] {
        if packed(value_drag::to_rgba(self.picked)) == color { self.picked } else { value_drag::to_hsva(channels(color)) }
    }
}

impl Workbench {
    /// Shows these colors. They are written once the pointer lets go.
    fn show_own(&mut self, own: Own, keep: bool, cx: &mut App) {
        theme::set_own(own);
        crate::script::component::paint(cx);
        if let Err(error) = self.layout.set_own(own, keep) {
            self.status = format!("Impossible d’enregistrer les couleurs. {error}");
        }
    }

    pub(crate) fn finish_own(&mut self, slot: Slot, text: &str, cx: &mut App) -> Result<(), String> {
        let (own, dark) = (self.layout.own(), theme::dark());
        let current = optics::PropertyValue::Color(channels(own.get(slot, dark)));
        let Some(optics::PropertyValue::Color(color)) = current.parse(text) else {
            return Err("Entrez une couleur comme #3D7DE0.".into());
        };
        self.show_own(own.with(slot, dark, packed(color)), true, cx);
        Ok(())
    }

    fn drag_own(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (Some(slot), Some(part)) = (self.own.open, self.own.drag) else { return };
        let Some(area) = self.own.parts.borrow().get(&part).copied() else { return };
        let (own, dark) = (self.layout.own(), theme::dark());
        let mut hsva = self.own.hsva(own.get(slot, dark));
        value_drag::pick(part, &mut hsva, area, at);
        self.own.picked = hsva;
        self.show_own(own.with(slot, dark, packed(value_drag::to_rgba(hsva))), false, cx);
        cx.notify();
    }

    /// The two colors, and the picker of the one that is open.
    pub(crate) fn own_rows(&self, cx: &mut Context<Self>) -> Div {
        let (own, dark, palette) = (self.layout.own(), theme::dark(), theme::get());
        let fields = [(Slot::Accent, "Accent"), (Slot::Ground, if dark { "Fond sombre" } else { "Fond clair" })].map(|(slot, label)| {
            let (color, open) = (own.get(slot, dark), self.own.open == Some(slot));
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_size(theme::text(12.))
                .child(div().w(theme::text(70.)).child(label))
                .child(
                    div()
                        .id(format!("own-{slot:?}"))
                        .relative()
                        .size(theme::tall(20.))
                        .rounded(theme::small())
                        .border_1()
                        .border_color(rgb(if open { palette.accent } else { palette.border }))
                        .bg(rgb(color))
                        .cursor_pointer()
                        .tooltip(theme::hint("Choisir une couleur"))
                        .children(self.point_of(format!("own:{slot:?}"), cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.number_input = None;
                            this.own.open = if this.own.open == Some(slot) { None } else { Some(slot) };
                            cx.notify();
                        })),
                )
                .child(div().w(px(80.)).flex().child(self.property_field(InputTarget::Own(slot), "", format!("#{color:06X}"), true, format!("own:text:{slot:?}"), cx)))
        });
        let picker = self.own.open.map(|slot| {
            let hsva = self.own.hsva(own.get(slot, dark));
            let part = |part: Part, cx: &mut Context<Self>| {
                let parts = Rc::clone(&self.own.parts);
                div()
                    .relative()
                    .children(self.point_of(format!("own:{part:?}"), cx))
                    .w_full()
                    .h(px(if part == Part::Shades { 96. } else { 14. }))
                    .rounded(theme::small())
                    .overflow_hidden()
                    .cursor_crosshair()
                    .child(canvas(move |bounds, _, _| { parts.borrow_mut().insert(part, bounds); }, move |bounds, (), window, _| value_drag::paint(bounds, part, hsva, window)).size_full())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.number_input = None;
                            this.own.drag = Some(part);
                            this.drag_own(event.position, cx);
                        }),
                    )
            };
            div().flex_1().min_w_0().flex().flex_col().gap_1().child(part(Part::Shades, cx)).child(part(Part::Hue, cx))
        });
        let entity = cx.entity();
        // The pointer may leave the picker during a drag.
        let mouse = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let moving = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() {
                        moving.update(cx, |this, cx| {
                            if this.own.drag.is_some() {
                                this.drag_own(event.position, cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() {
                        entity.update(cx, |this, cx| {
                            if this.own.drag.take().is_some() {
                                this.show_own(this.layout.own(), true, cx);
                                cx.notify();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0();
        div().flex().gap_3().child(div().flex_none().flex().flex_col().gap_1().children(fields)).children(picker).child(mouse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_ground_stays_as_chosen_and_a_middle_gray_moves_away_from_the_text() {
        let own = Own { accent: 0xff8800, dark: 0x1a1b26, light: 0xfdf6e3 };
        assert_eq!([own.palette(true).panel, own.palette(false).panel], [0x1a1b26, 0xfdf6e3]);
        assert_eq!((own.palette(true).accent, own.palette(true).accent_ink), (0xff8800, 0x000000));
        let gray = Own { dark: 0x808080, light: 0x808080, ..own };
        assert!(gray.palette(true).panel < 0x808080 && gray.palette(false).panel > 0x808080);
    }

    #[test]
    fn colors_are_kept_to_the_last_digit() {
        for color in [0x000000, 0xffffff, 0x3d7de0, 0x808080, 0x010203] {
            assert_eq!(packed(channels(color)), color);
            assert_eq!(packed(value_drag::to_rgba(value_drag::to_hsva(channels(color)))), color);
        }
    }
}
