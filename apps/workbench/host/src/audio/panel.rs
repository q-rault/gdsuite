//! What the Audio panel draws: one strip for each bus, as Godot's Audio dock
//! draws them, and the settings of the chosen effect in the inspector. The
//! sizes and colors come from Godot's `editor_audio_buses.cpp`.

use super::{AUDIO, Bus, BusDrag, Channel, Choice, EffectDrag, Field, Menu, decibels, height_of, shown_volume};
use crate::inspector::InputTarget;
use crate::popup::Entry;
use crate::workspaces::DragLabel;
use crate::{Workbench, icons, layout::Panel, theme};
use crate::system::PathText as _;
use gpui::{
    Bounds, ContentMask, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Stateful, Window, canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, rgb,
    size,
};
use serde_json::{Value, json};

const STRIP: f32 = 144.;
/// Under this height, the panel scrolls.
const SHORTEST: f32 = 342.;
const METER: f32 = 128.;
const VU: f32 = 16.;
/// The width of the slider's column.
const SLIDER: f32 = 16.;
/// Where the meter's green turns to yellow, then to red.
const LOUD: f32 = 0.72;
const CLIPPED: f32 = 0.74;
/// From the lowest volume to the loudest, for a channel that plays, then for a silent one.
const PLAYING: [u32; 3] = [0x00ff1a, 0xffff1a, 0xff0000];
const QUIET: [u32; 3] = [0x002626, 0x262626, 0x001326];
/// The colors of Solo, Mute and Bypass: their pressed letter, and the line under it.
const SOLO: (u32, u32) = (0xffffba, 0xaa9b4a);
const MUTE: (u32, u32) = (0xffe7e7, 0xd25c5c);
const BYPASS: (u32, u32) = (0xe7ffff, 0x5cb6d2);

/// A color as dark as Godot tints what a meter does not reach.
fn under(color: u32) -> u32 {
    [16, 8, 0].iter().fold(0, |all, shift| all | (((color >> shift & 0xff) * 15 / 100) << shift))
}

/// One bar of a meter: its level in bright colors over the rest, and the mark that stays.
fn paint_meter(bar: Bounds<Pixels>, channel: Option<(bool, [f32; 2])>, window: &mut Window) {
    let shades = |colors: [u32; 3], window: &mut Window| {
        let part = |from: f32, to: f32| Bounds::new(point(bar.left(), bar.bottom() - bar.size.height * to), size(bar.size.width, bar.size.height * (to - from)));
        let blend = |low: u32, high: u32| linear_gradient(0., linear_color_stop(rgb(low), 0.), linear_color_stop(rgb(high), 1.));
        window.paint_quad(fill(part(0., LOUD), blend(colors[0], colors[1])));
        window.paint_quad(fill(part(LOUD, CLIPPED), blend(colors[1], colors[2])));
        window.paint_quad(fill(part(CLIPPED, 1.), rgb(colors[2])));
    };
    let Some((active, [level, mark])) = channel else { return shades(QUIET, window) };
    shades(if active { PLAYING.map(under) } else { QUIET }, window);
    if level > 0. {
        let reached = Bounds::new(point(bar.left(), bar.bottom() - bar.size.height * level), size(bar.size.width, bar.size.height * level));
        window.with_content_mask(Some(ContentMask { bounds: reached }), |window| shades(PLAYING, window));
    }
    if mark > 0. {
        let color = PLAYING[if mark >= CLIPPED { 2 } else if mark >= LOUD / 2. { 1 } else { 0 }];
        window.paint_quad(fill(Bounds::new(point(bar.left(), bar.bottom() - bar.size.height * mark), size(bar.size.width, px(2.))), rgb(color)));
    }
}

impl Workbench {
    /// S, M and B: a line in their color while they are pressed.
    #[allow(clippy::too_many_arguments)]
    fn bus_switch(&self, icon: &str, colors: (u32, u32), hint: &'static str, op: &'static str, bus: usize, on: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(format!("audio:{op}:{bus}"))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(theme::tall(28.))
            .border_b_3()
            .border_color(if on { rgb(colors.1) } else { gpui::rgba(0) })
            .cursor_pointer()
            .tooltip(theme::hint(hint))
            .children(self.property_point(format!("audio:{op}:{bus}"), cx))
            .child(theme::icon(icon, if on { colors.0 } else { theme::get().text }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if let Err(error) = this.edit_bus(op, bus, json!({ "value": !on })) {
                        this.status = error;
                    }
                    cx.notify();
                }),
            )
    }

    /// A control that opens one of the menus under the pointer, or closes it.
    fn menu_opener(&self, control: Div, id: String, menu: Menu, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = self.audio.menu.is_some_and(|(shown, _)| shown == menu);
        control.id(id.clone()).relative().cursor_pointer().children(self.property_point(id, cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.audio.menu = (!open).then_some((menu, event.position));
                cx.notify();
            }),
        )
    }

    /// Godot's vertical slider, the two bars of each channel, and the scale.
    fn bus_meters(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let volume = self.audio.volume(index);
        let palette = theme::get();
        let (track, level, thumb) = (palette.field, palette.muted, palette.text);
        let channels: Vec<Channel> = self.audio.levels.get(index).cloned().unwrap_or_default();
        let entity = cx.entity();
        let dragged = self.audio.fader.is_some_and(|(bus, _)| bus == index);
        let slider = div()
            .id(format!("audio-slider-{index}"))
            .relative()
            .flex_none()
            .w(px(SLIDER))
            .h_full()
            .cursor_pointer()
            .tooltip(theme::hint(format!("{} · double-clic pour taper le volume", decibels(volume))))
            .children(self.point_of(format!("audio:slider:{index}"), cx))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.audio.faders.insert(index, bounds);
                        })
                    },
                    move |bounds: Bounds<Pixels>, _, window, _| {
                        let top = bounds.bottom() - bounds.size.height * height_of(volume) as f32;
                        let middle = bounds.center().x;
                        let line = |from: Pixels, to: Pixels, color: u32| fill(Bounds::new(point(middle - px(2.), from), size(px(4.), to - from)), rgb(color)).corner_radii(px(2.));
                        window.paint_quad(line(bounds.top(), bounds.bottom(), track));
                        window.paint_quad(line(top, bounds.bottom(), level));
                        let knob = |half: f32, color: u32| fill(Bounds::new(point(middle - px(half), top - px(half)), size(px(2. * half), px(2. * half))), rgb(color)).corner_radii(px(half));
                        window.paint_quad(knob(6., level));
                        window.paint_quad(knob(4., thumb));
                    },
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // The strip under it does not move with the slider.
                    cx.stop_propagation();
                    this.audio.focus = Some((index, None));
                    if event.click_count == 2 {
                        this.type_volume(index, window, cx);
                    } else {
                        this.press_fader(index, event.position, crate::keys::command(event.modifiers));
                    }
                    cx.notify();
                }),
            );
        let count = channels.len().max(1);
        let bars = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, (), window, _| {
                for bar in 0..2 * count {
                    let channel = channels.get(bar / 2).map(|channel| (channel.active, if bar % 2 == 0 { channel.left } else { channel.right }));
                    paint_meter(Bounds::new(point(bounds.left() + px((VU + 4.) * bar as f32), bounds.top()), size(px(VU), bounds.size.height)), channel, window);
                }
            },
        )
        .flex_none()
        .w(px((VU + 4.) * (2 * count) as f32 - 4.))
        .h_full();
        let text = palette.text;
        let notches = (0..15).map(|step| 6. - 6. * f64::from(step)).map(move |volume| {
            let named = volume >= -6. || volume == -24. || volume == -72.;
            let top = gpui::relative(1. - height_of(volume) as f32);
            div()
                .absolute()
                .left_0()
                .top(top)
                .child(div().absolute().left_0().top_0().w(px(5.)).h(px(1.)).bg(rgb(text)))
                .children(named.then(|| div().absolute().left(px(7.)).top(px(-9.)).line_height(px(18.)).whitespace_nowrap().child(format!("{volume:+} dB"))))
        });
        div()
            .relative()
            .flex()
            .flex_none()
            .h(px(METER))
            .gap(px(4.))
            .child(slider)
            .child(bars)
            .child(div().relative().flex_1().h_full().children(notches))
            .children(dragged.then(|| {
                div()
                    .absolute()
                    .left(px(SLIDER + 4.))
                    .top(gpui::relative(1. - height_of(volume) as f32))
                    .mt(px(-10.))
                    .px_1()
                    .rounded(crate::theme::small())
                    .bg(rgb(palette.field))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .child(decibels(volume))
            }))
    }

    /// Follows the slider outside its strip, and the end of a drag.
    fn fader_mouse(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entity = cx.entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let moving = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                        moving.update(cx, |this, cx| {
                            if this.move_fader(event.position, crate::keys::command(event.modifiers)) {
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() && event.button == MouseButton::Left {
                        entity.update(cx, |this, cx| {
                            if this.release_fader() || this.audio.dragged.take().is_some() {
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

    /// The effects of a bus, then the button that adds one.
    fn bus_effects(&self, index: usize, bus: &Bus, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let palette = theme::get();
        let accent = palette.accent;
        // An effect dropped on the upper half of a row goes before it.
        let half = |at: usize, lower: bool, cx: &mut Context<Self>| {
            let zone = div().id(format!("audio-drop-{index}-{at}-{lower}")).absolute().left_0().right_0().h(gpui::relative(0.5)).border_color(gpui::rgba(0));
            let zone = if lower { zone.bottom_0().border_b_2() } else { zone.top_0().border_t_2() };
            zone.drag_over::<EffectDrag>(move |zone, _, _, _| zone.border_color(rgb(accent))).on_drop(cx.listener(move |this, drag: &EffectDrag, _, cx| {
                this.drop_effect((drag.0, drag.1), index, at + usize::from(lower));
                cx.notify();
            }))
        };
        let mut rows: Vec<_> = bus
            .effects
            .iter()
            .enumerate()
            .map(|(at, effect)| {
                let active = self.audio.focus == Some((index, Some(at))) || self.audio.chosen == Some((index, at));
                let enabled = effect.enabled;
                let id = format!("audio:effect:{index}:{at}");
                let name = effect.name.clone();
                div()
                    .id(id.clone())
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(theme::tall(24.))
                    .gap(px(6.))
                    .px(px(4.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(active, |row| row.bg(rgb(palette.selected)))
                    .when(!active, |row| row.hover(|style| style.bg(rgb(palette.hover))))
                    .child(
                        div()
                            .id(format!("audio-check-{index}-{at}"))
                            .relative()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(16.))
                            .rounded(px(3.))
                            .bg(rgb(if enabled { palette.accent } else { palette.control }))
                            .children(enabled.then(|| theme::icon(icons::CHECK, palette.accent_ink).size(px(12.))))
                            .children(self.property_point(format!("audio:enabled:{index}:{at}"), cx))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Err(error) = this.edit_bus("effect_enabled", index, json!({ "effect": at, "value": !enabled })) {
                                        this.status = error;
                                    }
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(div().relative().flex_1().min_w_0().truncate().children(self.property_point(id, cx)).child(effect.name.clone()))
                    .children(self.point_of(format!("audio:row:{index}:{at}"), cx))
                    .child(half(at, false, cx))
                    .child(half(at, true, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.audio.focus = Some((index, Some(at)));
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose_effect((index, at), cx);
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.audio.focus = Some((index, Some(at)));
                            this.audio.menu = Some((Menu::Effect(index, at), event.position));
                            cx.notify();
                        }),
                    )
                    .on_drag(EffectDrag(index, at), move |_, _, _, cx| cx.new(|_| DragLabel(name.clone().into())))
            })
            .collect();
        let end = bus.effects.len();
        let add = div().flex().flex_none().items_center().h(theme::tall(24.)).px(px(8.)).rounded(px(4.)).hover(|style| style.bg(rgb(palette.hover)));
        rows.push(
            self.menu_opener(add, format!("audio:choose:effect:{index}"), Menu::AddEffect(index), cx)
                .child(div().flex_1().min_w_0().truncate().child("Ajouter effet"))
                .child(theme::icon("GuiOptionArrow", palette.text).size(px(12.)))
                .drag_over::<EffectDrag>(move |row, _, _, _| row.border_t_2().border_color(rgb(accent)))
                .on_drop(cx.listener(move |this, drag: &EffectDrag, _, cx| {
                    this.drop_effect((drag.0, drag.1), index, end);
                    cx.notify();
                })),
        );
        rows
    }

    fn bus_strip(&self, index: usize, bus: &Bus, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let master = index == 0;
        let idle = self.properties.pending_edit.is_none();
        let focused = !master && self.audio.active && self.audio.focus.is_some_and(|(focus, _)| focus == index);
        let name = if master {
            div().flex().flex_none().items_center().h(theme::tall(28.)).px(px(8.)).rounded(px(4.)).bg(rgb(palette.panel)).child(div().truncate().child(bus.name.clone()))
        } else {
            self.property_field(InputTarget::Audio(Field::Name(index)), "", bus.name.clone(), idle, format!("audio:name:{index}"), cx).flex_none().h(theme::tall(28.)).px(px(8.)).text_size(theme::text(14.))
        };
        let typed = InputTarget::Audio(Field::Volume(index));
        let typing = self.number_input.as_ref().is_some_and(|input| input.target == typed);
        let buttons = if typing {
            div().flex().flex_none().h(theme::tall(28.)).items_center().child(self.property_field(typed, "dB", shown_volume(self.audio.volume(index)), idle, format!("audio:volume:{index}"), cx))
        } else {
            let options = theme::icon_quiet("GuiTabMenuHl");
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(theme::tall(28.))
                .gap(px(4.))
                .child(self.bus_switch("AudioBusSolo", SOLO, "Solo", "solo", index, bus.solo, cx))
                .child(self.bus_switch("AudioBusMute", MUTE, "Rendre muet", "mute", index, bus.mute, cx))
                .child(self.bus_switch("AudioBusBypass", BYPASS, "Contourner", "bypass", index, bus.bypass, cx))
                .child(div().relative().flex_1().h_full().children(self.property_point(format!("audio:grip:{index}"), cx)))
                .child(self.menu_opener(options, format!("audio:options:{index}"), Menu::Bus(index), cx).tooltip(theme::hint("Options de bus")))
        };
        // An unknown bus gets nothing: Godot sends to Master.
        let known = self.audio.buses[..index].iter().any(|other| other.name == bus.send);
        let send = if master { "Speakers".to_owned() } else if known { bus.send.clone() } else { "Master".to_owned() };
        let color = if master { palette.disabled } else { palette.text };
        let send = div()
            .flex()
            .flex_none()
            .items_center()
            .h(theme::tall(32.))
            .px(px(8.))
            .rounded(px(4.))
            .text_color(rgb(color))
            .when(!master, |send| send.bg(rgb(palette.field)).hover(|style| style.bg(rgb(palette.hover))))
            .child(div().flex_1().min_w_0().truncate().child(send))
            .child(theme::icon("GuiOptionArrow", color).size(px(12.)));
        let send = if master { send.id("audio-speakers") } else { self.menu_opener(send, format!("audio:choose:send:{index}"), Menu::Send(index), cx).tooltip(theme::hint("Envoyer vers")) };
        let (accent, label) = (palette.accent, bus.name.clone());
        let entity = cx.entity();
        let strip = div()
            .id(format!("audio-strip-{index}"))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.))
            .w(px(STRIP))
            .h_full()
            .min_h(px(SHORTEST))
            .p(px(6.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(if focused { accent } else { palette.control }))
            .bg(rgb(if theme::godot_style() { if master { palette.over_panel(0.09) } else { palette.control } } else { palette.chrome }))
            .child(name)
            .child(buttons)
            .child(div().flex_none().h(px(2.)).my(px(1.)).bg(rgb(palette.border)))
            .child(div().flex_none().h(px(2.)))
            .child(self.bus_meters(index, cx))
            .child(div().flex_none().h(px(2.)))
            .child(
                div()
                    .id(format!("audio-list-{index}"))
                    .flex_1()
                    .min_h(px(80.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .rounded(px(4.))
                    .p(px(3.))
                    .bg(rgb(palette.field))
                    .children(self.bus_effects(index, bus, cx)),
            )
            .child(send)
            .relative()
            .children(self.point_of(format!("audio:bus:{index}"), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.audio.focus = Some((index, None));
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.audio.focus = Some((index, None));
                    this.audio.menu = Some((Menu::Bus(index), event.position));
                    cx.notify();
                }),
            );
        if master {
            return strip;
        }
        strip
            .drag_over::<BusDrag>(move |strip, drag, _, _| if drag.0 == index { strip } else { strip.border_color(rgb(accent)) })
            .on_drop(cx.listener(move |this, drag: &BusDrag, _, cx| {
                this.drop_bus(drag.0, index);
                cx.notify();
            }))
            .on_drag(BusDrag(index), move |_, _, _, cx| {
                entity.update(cx, |this, _| this.audio.dragged = Some(index));
                cx.new(|_| DragLabel(label.clone().into()))
            })
    }

    /// The place after the last bus, shown while another one is dragged.
    fn bus_end(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let end = self.audio.buses.len();
        self.audio.dragged.filter(|&bus| bus + 1 < end)?;
        let palette = theme::get();
        let accent = palette.accent;
        Some(
            div()
                .id("audio-end")
                .relative()
                .flex_none()
                .w(px(STRIP))
                .h_full()
                .min_h(px(SHORTEST))
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(palette.control))
                .bg(rgb(palette.control))
                .children(self.property_point("audio:end".into(), cx))
                .drag_over::<BusDrag>(move |strip, _, _, _| strip.border_color(rgb(accent)))
                .on_drop(cx.listener(move |this, drag: &BusDrag, _, cx| {
                    this.drop_bus(drag.0, end);
                    cx.notify();
                })),
        )
    }

    fn audio_entries(&self, menu: Menu) -> Vec<Entry<Choice>> {
        let entry = |label: &str, choice: Choice| Entry::new(label, choice);
        let edit = |op: &'static str, bus: usize, more: Value| Choice::Edit(op, bus, more);
        let keys = |command| self.shortcut_text(command).map(|keys| keys.to_string());
        match menu {
            Menu::Layout => vec![
                entry("Nouvelle disposition…", Choice::NewLayout),
                entry("Charger…", Choice::LoadLayout),
                entry("Charger la disposition par défaut", Choice::DefaultLayout),
                entry("Enregistrer sous…", Choice::SaveLayoutAs),
            ],
            Menu::Bus(bus) => vec![
                Entry { keys: keys(crate::commands::Command::Duplicate), ..entry("Dupliquer le bus", edit("duplicate", bus, json!({}))) },
                Entry { label: "Supprimer le bus".into(), keys: keys(crate::commands::Command::Delete), choice: (bus > 0).then(|| edit("remove", bus, json!({}))), ..Default::default() },
                entry("Réinitialiser le volume", edit("volume", bus, json!({ "value": 0. }))),
                entry("Taper le volume…", Choice::TypeVolume(bus)),
            ],
            Menu::Effect(bus, effect) => vec![entry("Supprimer l’effet", edit("effect_remove", bus, json!({ "effect": effect })))],
            Menu::AddEffect(bus) => self.audio.classes.iter().map(|class| entry(class, edit("effect_add", bus, json!({ "value": class })))).collect(),
            // Godot mixes the buses from the last to the first: a bus sends to one before it.
            Menu::Send(bus) => self.audio.buses.iter().take(bus).map(|other| entry(&other.name, edit("send", bus, json!({ "value": other.name })))).collect(),
        }
    }

    fn audio_menu(&self, cx: &mut Context<Self>) -> Option<gpui::Deferred> {
        let (menu, at) = self.audio.menu?;
        Some(self.popup("audio", at, self.audio.pane, self.audio_entries(menu), Self::choose_audio, |menu| menu, cx))
    }

    pub(crate) fn audio_panel(&self, cx: &mut Context<Self>) -> Div {
        let audio = &self.audio;
        let palette = theme::get();
        let step = |redo: bool, cx: &mut Context<Self>| {
            let enabled = !if redo { &audio.future } else { &audio.past }.is_empty();
            let icon = if redo { format!("{}.mirrored", icons::UNDO) } else { icons::UNDO.to_owned() };
            theme::icon_action(&icon, enabled)
                .id(if redo { "audio-redo" } else { "audio-undo" })
                .relative()
                .tooltip(theme::hint(if redo { "Rétablir une modification des bus" } else { "Annuler une modification des bus" }))
                .children(self.property_point(if redo { "audio:redo" } else { "audio:undo" }.into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.audio_history(redo);
                        cx.notify();
                    }),
                )
        };
        let file = audio.file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.))
            .px(px(10.))
            .gap(px(4.))
            .child(div().flex_none().mr(px(10.)).child("Disposition :"))
            .child(div().id("audio-file").flex_1().min_w_0().truncate().tooltip(theme::hint(audio.file.slashed())).child(file))
            // Not in Godot, which undoes the buses with the scene.
            .child(step(false, cx))
            .child(step(true, cx))
            .child(self.menu_opener(theme::icon_quiet("GuiTabMenuHl"), "audio:layout".into(), Menu::Layout, cx));
        let enabled = self.properties.pending_edit.is_none();
        let add = div().flex().flex_none().items_center().justify_center().w(px(STRIP)).h_full().min_h(px(SHORTEST)).rounded(px(4.)).bg(rgb(palette.field)).child(
            div()
                .id("audio-add")
                .relative()
                .flex()
                .items_center()
                .gap(px(4.))
                .h(theme::tall(32.))
                .px(px(8.))
                .rounded(px(4.))
                .cursor_pointer()
                .bg(rgb(palette.control))
                .hover(|style| style.bg(rgb(palette.hover)))
                .text_color(rgb(if enabled { palette.text } else { palette.disabled }))
                .tooltip(theme::hint("Ajouter un nouveau bus audio à cette disposition."))
                .children(self.property_point("audio:add".into(), cx))
                .child(theme::icon(icons::ADD, palette.text))
                .child("Ajouter un bus")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if let Err(error) = this.edit_bus("add", 0, json!({})) {
                            this.status = error;
                        }
                        cx.notify();
                    }),
                ),
        );
        let body = match &audio.error {
            Some(error) => div().p_3().text_color(rgb(palette.warning)).child(error.clone()).into_any_element(),
            None => div()
                .id("audio-buses")
                .size_full()
                .overflow_scroll()
                .track_scroll(&audio.scroll)
                .flex()
                .gap(px(4.))
                .p(px(6.))
                .children(audio.buses.iter().enumerate().map(|(index, bus)| self.bus_strip(index, bus, cx)))
                .children(self.bus_end(cx))
                .child(add)
                .into_any_element(),
        };
        let entity = cx.entity();
        // In the Workbench interface, the panel keeps its name and its grip.
        let title = (!theme::godot()).then(|| self.pane_header(Panel::Audio, "", None, cx));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.panel))
            .text_size(theme::text(14.))
            // Before the controls inside: they may open a field or start an edit.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.audio.active = true;
                this.audio.focus = None;
            }))
            .child(canvas(move |bounds, _, cx| entity.update(cx, |this, _| this.audio.pane = bounds), |_, _, _, _| {}).absolute().inset_0())
            .children(title)
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
            .child(self.fader_mouse(cx))
            .children(self.audio_menu(cx))
    }

    /// The settings of the chosen effect, in place of the node's.
    pub(crate) fn effect_inspector(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (bus, effect) = self.audio.effect()?;
        let geometry = cx.entity();
        let palette = theme::get();
        let mut rows = Vec::new();
        let mut heading = String::new();
        for (index, (depth, property)) in self.effect_rows().into_iter().enumerate() {
            if property.group != heading {
                heading.clone_from(&property.group);
                rows.push(div().flex_none().px_1().pt_1().text_color(rgb(palette.muted)).child(heading.clone()));
            }
            rows.push(self.property_row(AUDIO, index, depth, property, cx).flex_none());
        }
        if rows.is_empty() && !self.audio.waiting() && self.audio.listed {
            rows.push(div().p_2().text_color(rgb(palette.muted)).child("Cet effet n’a pas de réglage."));
        }
        let title = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(effect.name.clone()))
                    .child(div().truncate().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(format!("AudioEffect{} · bus {}", effect.class, bus.name))),
            )
            .child(
                theme::icon_quiet(icons::CLOSE)
                    .id("audio-effect-close")
                    .size(theme::tall(24.))
                    .relative()
                    .tooltip(theme::hint("Revenir au nœud"))
                    .children(self.property_point("audio:close".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.audio.chosen = None;
                            this.number_input = None;
                            cx.notify();
                        }),
                    ),
            );
        Some(
            div()
                .size_full()
                .relative()
                .flex()
                .flex_col()
                .overflow_hidden()
                .bg(rgb(palette.panel))
                // The effect is undone with the buses.
                .capture_any_mouse_down(cx.listener(|this, _, _, _| this.audio.active = true))
                .child(self.pane_header(Panel::Inspector, "", None, cx))
                .child(title)
                .child(div().id("audio-effect").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.properties.scroll).p_1().flex().flex_col().gap_1().children(rows))
                .child(self.value_mouse(cx))
                .child(canvas(move |bounds, _, cx| geometry.update(cx, |this, _| this.inspector_pane = bounds), |_, _, _, _| {}).absolute().inset_0()),
        )
    }
}
