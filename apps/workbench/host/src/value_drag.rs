//! The values the pointer drags in the inspector: numbers, dragged sideways on
//! their field, and colors, in the picker under their row. The preview shows
//! the value while the drag lasts, then Godot writes it as one edit.

use crate::inspector::{InputTarget, NumberInput};
use crate::properties::{NodeProperty, NumberRange};
use crate::{Workbench, icons, theme};
use gpui::{
    Background, Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgb, size,
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// A press that moves less than this, in pixels, is a click.
const MOVED: f32 = 2.;
/// Shift makes a drag this much finer, as in Godot.
const FINE: f64 = 0.1;
const SHADES_HEIGHT: f32 = 96.;
const STRIP_HEIGHT: f32 = 14.;

/// Hue, saturation, value and alpha, from 0 to 1.
pub(crate) type Hsva = [f64; 4];

/// The parts of the color picker.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Part {
    /// Saturation from left to right, value from bottom to top.
    Shades,
    Hue,
    Alpha,
}

enum What {
    Number {
        component: usize,
        start: f64,
        range: NumberRange,
        whole: bool,
        /// The field's text, opened by a press that does not move.
        input: NumberInput,
    },
    Color(Part, Hsva),
    /// The layers, and what the pointer gives those it crosses: nothing after a click with Command.
    Layers { kind: String, value: u32, paints: Option<bool> },
}

struct Drag {
    /// The property, by its chained name.
    name: String,
    original: Value,
    from: f32,
    width: f32,
    moved: bool,
    what: What,
}

#[derive(Default)]
pub struct Values {
    drag: Option<Drag>,
    /// The value as the drag leaves it, shown until Godot lists the node again.
    shown: Option<(String, Value)>,
    /// The color whose picker is open.
    picker: Option<String>,
    /// The last color picked: a gray or a black has no hue of its own.
    picked: Hsva,
    fields: HashMap<(String, usize), Bounds<Pixels>>,
    parts: HashMap<Part, Bounds<Pixels>>,
}

impl Values {
    /// Godot answered: the inspector shows what the scene holds.
    pub fn settle(&mut self) {
        if self.drag.is_none() {
            self.shown = None;
        }
    }

    pub fn shown(&self, name: &str) -> Option<&Value> {
        self.shown.as_ref().filter(|(shown, _)| shown == name).map(|(_, value)| value)
    }

    /// The color in the picker, with the hue the user chose while the color is still the same.
    fn hsva(&self, color: [f64; 4]) -> Hsva {
        let same = to_rgba(self.picked).iter().zip(color).all(|(a, b)| (a - b).abs() < 0.002);
        if same { self.picked } else { to_hsva(color) }
    }
}

pub(crate) fn to_hsva([r, g, b, a]: [f64; 4]) -> Hsva {
    let [r, g, b] = [r, g, b].map(|channel| channel.clamp(0., 1.));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let span = max - min;
    let hue = if span == 0. {
        0.
    } else if max == r {
        ((g - b) / span).rem_euclid(6.)
    } else if max == g {
        (b - r) / span + 2.
    } else {
        (r - g) / span + 4.
    };
    [hue / 6., if max == 0. { 0. } else { span / max }, max, a.clamp(0., 1.)]
}

pub(crate) fn to_rgba([h, s, v, a]: Hsva) -> [f64; 4] {
    let channel = |offset: f64| {
        let k = (offset + h * 6.).rem_euclid(6.);
        v - v * s * k.min(4. - k).clamp(0., 1.)
    };
    [channel(5.), channel(3.), channel(1.), a]
}

/// Without the noise of the multiplications, which a scene would keep: 0.3, not 0.30000000000000004.
fn tidy(value: f64) -> f64 {
    (value * 1e9).round() / 1e9
}

/// The number after a drag of `pixels` on a field this wide.
fn dragged(start: f64, pixels: f64, width: f64, range: &NumberRange, whole: bool) -> f64 {
    let speed = if range.slider { (range.max - range.min) / width.max(1.) } else { range.pixel };
    let value = start + pixels * speed;
    let origin = if range.slider { range.min } else { 0. };
    let value = if range.step > 0. { ((value - origin) / range.step).round() * range.step + origin } else { value };
    let value = range.clamp(value);
    tidy(if whole { value.round() } else { value })
}

/// How far a value is between the bounds of its slider.
fn filled(value: f64, range: &NumberRange) -> Option<f32> {
    range.slider.then(|| ((value - range.min) / (range.max - range.min)).clamp(0., 1.) as f32)
}

fn color_of(property: &NodeProperty) -> [f64; 4] {
    let channels = property.components();
    [0, 1, 2, 3].map(|index| channels.get(index).copied().unwrap_or(1.))
}

fn rgba([r, g, b, a]: [f64; 4]) -> Rgba {
    Rgba { r: r as f32, g: g as f32, b: b as f32, a: a as f32 }
}

fn share(at: Pixels, start: Pixels, length: Pixels) -> f64 {
    f64::from(f32::from(at - start) / f32::from(length).max(1.)).clamp(0., 1.)
}

/// The color under the pointer, in a part of the picker.
pub(crate) fn pick(part: Part, hsva: &mut Hsva, area: Bounds<Pixels>, at: Point<Pixels>) {
    let across = share(at.x, area.origin.x, area.size.width);
    match part {
        Part::Shades => (hsva[1], hsva[2]) = (across, 1. - share(at.y, area.origin.y, area.size.height)),
        // The right end is red again: stay just before it, so that the marker does not jump.
        Part::Hue => hsva[0] = across.min(0.9999),
        Part::Alpha => hsva[3] = across,
    }
}

impl Workbench {
    /// Shows a value on the live scene, which the file does not have yet.
    pub(crate) fn show_live(&mut self, name: &str, value: &Value) {
        // The preview keeps the settings it started with.
        if name.starts_with(crate::project::PREFIX) || name.starts_with(crate::import::PREFIX) || name.starts_with(crate::export::PREFIX) || name.starts_with(crate::audio::PREFIX) {
            return;
        }
        if let Some(path) = self.properties.path.clone() {
            self.send(&format!("property_live {}", json!({ "path": path, "property": name, "value": value })));
        }
    }

    /// The live scene goes back to what the file holds.
    pub(crate) fn end_live(&mut self) {
        self.send("live_end");
    }

    fn press_number(&mut self, name: &str, component: usize, input: NumberInput, event: &MouseDownEvent) {
        let Some(property) = self.find_property(name).cloned() else { return };
        let start = if property.value.is_array() { property.components().get(component).copied() } else { property.number() };
        let (Some(start), Some(range)) = (start, property.range) else { return };
        let width = self.values.fields.get(&(name.to_owned(), component)).map_or(100., |bounds| f32::from(bounds.size.width));
        let what = What::Number { component, start, range, whole: property.kind == "int", input };
        self.values.drag = Some(Drag { name: name.to_owned(), original: property.value, from: f32::from(event.position.x), width, moved: false, what });
    }

    fn press_color(&mut self, name: &str, part: Part, at: Point<Pixels>) {
        if self.busy() || self.properties.pending_edit.is_some() || self.values.drag.is_some() {
            return;
        }
        let Some(property) = self.find_property(name).cloned() else { return };
        let hsva = self.values.hsva(color_of(&property));
        self.values.drag =
            Some(Drag { name: name.to_owned(), original: property.value, from: f32::from(at.x), width: 0., moved: true, what: What::Color(part, hsva) });
        self.drag_to(at, false);
    }

    /// The pressed layer changes at once, then the pointer gives the others the same state.
    pub(crate) fn press_layer(&mut self, name: &str, index: usize, alone: bool) {
        if self.busy() || self.properties.pending_edit.is_some() || self.values.drag.is_some() {
            return;
        }
        let Some(property) = self.find_property(name).cloned() else { return };
        let before = property.number().unwrap_or_default() as i64 as u32;
        let value = if alone { crate::layers::solo(before, index) } else { before ^ 1 << index };
        let what = What::Layers { kind: property.layers, value, paints: (!alone).then_some(value >> index & 1 == 1) };
        self.show_live(name, &json!(value));
        self.values.shown = Some((name.to_owned(), json!(value)));
        self.values.drag = Some(Drag { name: name.to_owned(), original: property.value, from: 0., width: 0., moved: true, what });
    }

    fn drag_to(&mut self, at: Point<Pixels>, fine: bool) -> bool {
        let Some(drag) = self.values.drag.as_mut() else { return false };
        let pixels = f32::from(at.x) - drag.from;
        drag.moved |= pixels.abs() > MOVED;
        if !drag.moved {
            return false;
        }
        let value = match &mut drag.what {
            What::Number { component, start, range, whole, .. } => {
                let pixels = f64::from(pixels) * if fine { FINE } else { 1. };
                let number = dragged(*start, pixels, f64::from(drag.width), range, *whole);
                let mut value = drag.original.clone();
                let number = if *whole { json!(number as i64) } else { json!(number) };
                match value.get_mut(*component) {
                    Some(slot) => *slot = number,
                    None => value = number,
                }
                value
            }
            What::Color(part, hsva) => {
                let Some(area) = self.values.parts.get(part) else { return false };
                pick(*part, hsva, *area, at);
                self.values.picked = *hsva;
                json!(to_rgba(*hsva).map(tidy))
            }
            What::Layers { kind, value, paints } => {
                let (Some(on), Some(index)) = (*paints, self.layers.cell_at(&drag.name, kind, at)) else { return false };
                *value = if on { *value | 1 << index } else { *value & !(1 << index) };
                json!(*value)
            }
        };
        let name = drag.name.clone();
        if self.values.shown(&name) != Some(&value) {
            self.show_live(&name, &value);
            self.values.shown = Some((name, value));
        }
        true
    }

    fn value_mouse_move(&mut self, event: &MouseMoveEvent) -> bool {
        if self.values.drag.is_none() {
            return false;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            return self.cancel_value_drag();
        }
        self.drag_to(event.position, event.modifiers.shift)
    }

    fn value_mouse_up(&mut self) -> bool {
        let Some(drag) = self.values.drag.take() else { return false };
        if !drag.moved {
            if let What::Number { input, .. } = drag.what {
                self.number_input = Some(input);
                self.status = "Entrée pour valider · Échap pour annuler".into();
            }
            return true;
        }
        let edit = match self.values.shown(&drag.name).cloned() {
            Some(value) if value != drag.original => self.edit_property(&drag.name, value),
            _ => Err(String::new()),
        };
        if let Err(error) = edit {
            self.values.shown = None;
            self.end_live();
            if !error.is_empty() {
                self.status = error;
            }
        }
        true
    }

    /// Escape leaves the value as it was.
    pub(crate) fn cancel_value_drag(&mut self) -> bool {
        if self.values.drag.take().is_none() {
            return false;
        }
        self.values.shown = None;
        self.end_live();
        self.status = "Modification annulée.".into();
        true
    }

    /// Follows a drag outside its field. One element of the inspector, always there.
    pub(crate) fn value_mouse(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entity = cx.entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let moving = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() {
                        moving.update(cx, |this, cx| {
                            if this.value_mouse_move(event) {
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() && event.button == MouseButton::Left {
                        entity.update(cx, |this, cx| {
                            if this.value_mouse_up() {
                                cx.notify();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// The field of a number: a click types in it, a drag changes it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn number_field(
        &self,
        property: &NodeProperty,
        component: usize,
        target: InputTarget,
        label: &'static str,
        value: String,
        editable: bool,
        point: String,
        cx: &mut Context<Self>,
    ) -> Div {
        let typing = self.number_input.as_ref().is_some_and(|input| input.target == target);
        let Some(range) = property.range.as_ref().filter(|_| !typing) else {
            return self.property_field(target, label, value, editable, point, cx);
        };
        let current = if property.value.is_array() { property.components().get(component).copied() } else { property.number() };
        let bar = current.and_then(|current| filled(current, range)).map(|share| {
            div().absolute().left_0().bottom_0().h(px(2.)).w(relative(share)).bg(rgb(if editable { theme::get().accent } else { theme::get().disabled }))
        });
        let (entity, key) = (cx.entity(), (property.name.clone(), component));
        let measured = key.clone();
        // The press replaces the field's own, which opens the text at once.
        self.property_field(target, label, value.clone(), false, point, cx)
            .overflow_hidden()
            .text_color(rgb(if editable || self.values.shown(&property.name).is_some() { theme::get().text } else { theme::get().disabled }))
            .child(
                canvas(move |bounds, _, cx| entity.update(cx, |this, _| this.values.fields.insert(measured.clone(), bounds)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .children(bar)
            .when(editable, |field| {
                field.cursor_ew_resize().hover(|style| style.bg(rgb(theme::get().control))).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        // Escape must reach the editor while the pointer drags.
                        window.focus(&this.focus, cx);
                        this.number_input = None;
                        this.press_number(&key.0, key.1, NumberInput { target, text: value.clone(), select_all: true }, event);
                        cx.notify();
                    }),
                )
            })
    }

    /// The color itself, which opens and closes its picker.
    pub(crate) fn color_swatch(&self, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = property.name.clone();
        let open = self.values.picker.as_ref() == Some(&name);
        div()
            .id(format!("swatch-{name}"))
            .relative()
            .flex_none()
            .size(theme::tall(18.))
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(if open { theme::get().accent } else { theme::get().border }))
            .bg(rgba(color_of(property)))
            .children(self.property_point(format!("swatch:{name}"), cx))
            .when(editable || open, |swatch| {
                swatch.cursor_pointer().tooltip(theme::hint("Choisir une couleur")).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.number_input = None;
                        this.values.picker = if this.values.picker.as_ref() == Some(&name) { None } else { Some(name.clone()) };
                        cx.notify();
                    }),
                )
            })
    }

    /// The picker under the row of an open color.
    pub(crate) fn color_picker(&self, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> Option<Div> {
        if property.kind != "color" || self.values.picker.as_ref() != Some(&property.name) {
            return None;
        }
        let hsva = self.values.hsva(color_of(property));
        let part = |part: Part, cx: &mut Context<Self>| {
            let (entity, name) = (cx.entity(), property.name.clone());
            div()
                .relative()
                .children(self.property_point(format!("picker:{part:?}"), cx))
                .w_full()
                .h(px(if part == Part::Shades { SHADES_HEIGHT } else { STRIP_HEIGHT }))
                .rounded(crate::theme::small())
                .overflow_hidden()
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            entity.update(cx, |this, _| this.values.parts.insert(part, bounds));
                        },
                        move |bounds, (), window, _| paint(bounds, part, hsva, window),
                    )
                    .size_full(),
                )
                .when(editable, |area| {
                    area.cursor_crosshair().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            window.focus(&this.focus, cx);
                            this.number_input = None;
                            this.press_color(&name, part, event.position);
                            cx.notify();
                        }),
                    )
                })
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(part(Part::Shades, cx))
                .child(part(Part::Hue, cx))
                .children((!property.opaque).then(|| part(Part::Alpha, cx))),
        )
    }

    /// Puts a property back to its default, as the arrow of Godot's inspector.
    pub(crate) fn revert_button(&self, property: &NodeProperty, enabled: bool, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let value = property.revert.clone()?;
        let name = property.name.clone();
        Some(
            theme::icon_action(icons::REVERT, enabled)
                .id(format!("revert-{name}"))
                .relative()
                .flex_none()
                .size(theme::tall(18.))
                .tooltip(theme::hint("Remettre la valeur par défaut"))
                .children(self.property_point(format!("revert:{name}"), cx))
                .when(enabled, |button| {
                    button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.number_input = None;
                            if let Err(error) = this.edit_property(&name, value.clone()) {
                                this.status = error;
                            }
                            cx.notify();
                        }),
                    )
                }),
        )
    }

    /// The pixel of a place in the open picker, for the tests.
    pub(crate) fn picker_at(&self, part: Part, (x, y): (f32, f32)) -> Point<Pixels> {
        let area = self.values.parts[&part];
        point(area.origin.x + area.size.width * x, area.origin.y + area.size.height * y)
    }

    /// The width of a number's field, for the tests.
    pub(crate) fn field_width(&self, name: &str, component: usize) -> Pixels {
        self.values.fields[&(name.to_owned(), component)].size.width
    }
}

/// A gradient from left to right.
fn across(from: [f64; 4], to: [f64; 4]) -> Background {
    linear_gradient(90., linear_color_stop(rgba(from), 0.), linear_color_stop(rgba(to), 1.))
}

pub(crate) fn paint(area: Bounds<Pixels>, part: Part, hsva: Hsva, window: &mut Window) {
    let [hue, saturation, value, alpha] = hsva;
    let marker = |x: f64, width: f32| {
        let left = area.origin.x + (area.size.width - px(width)) * x as f32;
        Bounds::new(point(left, area.origin.y), size(px(width), area.size.height))
    };
    match part {
        Part::Shades => {
            window.paint_quad(fill(area, across([1., 1., 1., 1.], to_rgba([hue, 1., 1., 1.]))));
            let shade = linear_gradient(180., linear_color_stop(rgba([0., 0., 0., 0.]), 0.), linear_color_stop(rgba([0., 0., 0., 1.]), 1.));
            window.paint_quad(fill(area, shade));
            let at = point(area.origin.x + area.size.width * saturation as f32, area.origin.y + area.size.height * (1. - value as f32));
            for (radius, color) in [(5., [0., 0., 0., 1.]), (4., [1., 1., 1., 1.]), (2.5, to_rgba([hue, saturation, value, 1.]))] {
                let dot = Bounds::new(at - point(px(radius), px(radius)), size(px(2. * radius), px(2. * radius)));
                window.paint_quad(fill(dot, rgba(color)).corner_radii(px(radius)));
            }
            return;
        }
        Part::Hue => {
            let step = area.size.width / 6.;
            for index in 0..6 {
                let band = Bounds::new(point(area.origin.x + step * index as f32, area.origin.y), size(step + px(0.5), area.size.height));
                let color = |index: i32| to_rgba([f64::from(index) / 6., 1., 1., 1.]);
                window.paint_quad(fill(band, across(color(index), color(index + 1))));
            }
        }
        Part::Alpha => {
            // Squares show through the transparent end.
            let side = area.size.height / 2.;
            window.paint_quad(fill(area, rgb(0xffffff)));
            for column in 0..(area.size.width / side).ceil() as usize {
                let corner = point(area.origin.x + side * column as f32, area.origin.y + side * (column % 2) as f32);
                window.paint_quad(fill(Bounds::new(corner, size(side, side)), rgb(0xa0a0a0)));
            }
            let [r, g, b, _] = to_rgba([hue, saturation, value, 1.]);
            window.paint_quad(fill(area, across([r, g, b, 0.], [r, g, b, 1.])));
        }
    }
    let share = if part == Part::Hue { hue } else { alpha };
    window.paint_quad(fill(marker(share, 6.), rgb(0x000000)));
    window.paint_quad(fill(marker(share, 6.).inset(px(1.5)), rgb(0xffffff)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(slider: bool) -> NumberRange {
        NumberRange { min: 0., max: 2., step: 0.1, less: false, greater: false, slider, pixel: 0.01, degrees: false }
    }

    #[test]
    fn a_drag_follows_the_range_of_its_property() {
        assert_eq!(dragged(1., 30., 100., &range(true), false), 1.6);
        assert_eq!(dragged(1., 500., 100., &range(true), false), 2., "the highest value");
        assert_eq!(dragged(1., -500., 100., &range(true), false), 0.);
        assert_eq!(dragged(0.2, 10., 100., &range(false), false), 0.3, "0.01 per pixel, without rounding noise");
        assert_eq!(dragged(1., 500., 100., &NumberRange { greater: true, ..range(true) }, false), 11.);
        assert_eq!(dragged(3., 9., 100., &NumberRange { step: 1., max: 9., pixel: 0.25, ..range(false) }, true), 5.);
        assert_eq!(filled(0.5, &range(true)), Some(0.25));
        assert_eq!(filled(0.5, &range(false)), None);
    }

    #[test]
    fn colors_go_to_hue_and_back() {
        for color in [[1., 0., 0., 1.], [0.2, 0.6, 0.4, 0.5], [0.1, 0.2, 0.9, 1.], [0.5, 0.5, 0.5, 0.], [1., 0.9, 0., 1.], [0.8, 0.1, 0.7, 1.]] {
            let back = to_rgba(to_hsva(color));
            assert!(back.iter().zip(color).all(|(a, b)| (a - b).abs() < 1e-9), "{color:?} {back:?}");
        }
        assert!((to_hsva([0., 1., 0., 1.])[0] - 1. / 3.).abs() < 1e-9);
    }

    #[test]
    fn a_gray_keeps_the_hue_that_was_picked() {
        let values = Values { picked: [0.6, 0., 0.5, 1.], ..Default::default() };
        assert_eq!(values.hsva([0.5, 0.5, 0.5, 1.])[0], 0.6);
        assert_eq!(values.hsva([1., 0., 0., 1.]), [0., 1., 1., 1.], "another color has its own");
    }

    #[test]
    fn the_value_shown_stays_during_a_drag() {
        let mut values = Values { shown: Some(("p".into(), json!(1))), ..Default::default() };
        assert_eq!(values.shown("p"), Some(&json!(1)));
        assert_eq!(values.shown("q"), None);
        values.settle();
        assert_eq!(values.shown("p"), None);
    }
}
