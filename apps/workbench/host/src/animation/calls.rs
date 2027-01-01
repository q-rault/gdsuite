//! Tracks that call a method or play a sound: the method or the file of a new
//! key, its arguments, and how the timeline draws them.

use super::{KeyInfo, ROW, Track, strip_row};
use crate::files::ProjectFileDrag;
use crate::inspector::{InputTarget, NumberInput};
use crate::{Workbench, find_files, theme};
use crate::system::PathText as _;
use gpui::{Context, Div, MouseButton, div, prelude::*, px, relative, rgb, rgba};
use serde::Deserialize;
use serde_json::json;

/// The files Godot imports as sounds.
const SOUNDS: [&str; 3] = ["wav", "ogg", "mp3"];
/// How many choices the row lists: the filter finds the others.
pub(crate) const LISTED: usize = 60;

/// A method of the node a track calls.
#[derive(Clone, Debug, Deserialize)]
pub struct MethodChoice {
    pub name: String,
    /// hop(height: float, label: String)
    pub signature: String,
}

/// What is typed for a key that calls or plays something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    /// The filter over the methods or the sounds: of a new key, or of the selected one.
    Choose { replace: bool },
    /// 1.5, "hop", Vector2(1, 2)
    Arguments,
}

/// Whether a name has every word of the filter.
pub(crate) fn named(name: &str, filter: &str) -> bool {
    let name = name.to_lowercase();
    filter.split_whitespace().all(|word| name.contains(&word.to_lowercase()))
}

/// The choices whose name has every word of the filter: its value, then what shows.
fn matching(choices: Vec<(String, String)>, filter: &str) -> Vec<(String, String)> {
    choices.into_iter().filter(|(name, _)| named(name, filter)).collect()
}

impl Track {
    /// Whether a new key needs a choice: Godot cannot guess it.
    fn calls(&self) -> bool {
        matches!(self.kind.as_str(), "method" | "audio")
    }
}

impl super::Animation {
    /// Where the times are, for the tests.
    pub(crate) fn timeline_bounds(&self) -> gpui::Bounds<gpui::Pixels> {
        self.timeline
    }
}

impl Workbench {
    fn call_track(&self) -> Option<&Track> {
        self.animation.current()?.1.tracks.get(self.animation.track?).filter(|track| track.calls())
    }

    /// The key button: a key of the value under the playhead, or a choice first.
    pub(super) fn insert_key(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if self.call_track().is_some() && self.keys_editable() {
            self.choose_call(false, window, cx);
        } else {
            self.edit_keys("insert", 0.);
        }
    }

    /// Lists the methods of the track's node, or the sounds of the project.
    fn choose_call(&mut self, replace: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let (Some(track), Some(index)) = (self.call_track(), self.animation.track) else { return };
        if track.kind == "method" {
            let (player, clip) = self.animation.current().map(|(player, clip)| (player.path.clone(), clip.name.clone())).unwrap_or_default();
            self.animation.request += 1;
            let request = self.animation.request;
            self.animation.methods = None;
            self.animation.pending_methods = Some(request);
            self.send(&format!("animation_methods {}", json!({ "request": request, "player": player, "animation": clip, "track": index })));
        } else {
            self.animation.sounds = find_files::files(self.files.root(), "", &SOUNDS).iter().map(|file| file.slashed()).collect();
        }
        self.number_input = Some(NumberInput { target: InputTarget::AnimationCall(Call::Choose { replace }), text: String::new(), select_all: false });
        self.status = "Tapez pour filtrer · Entrée prend le premier choix · Échap pour annuler".into();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The methods or the sounds to choose from, once Godot listed them.
    fn call_choices(&self, filter: &str) -> Option<Vec<(String, String)>> {
        let choices = if self.call_track()?.kind == "method" {
            self.animation.methods.as_ref()?.iter().map(|method| (method.name.clone(), method.signature.clone())).collect()
        } else {
            self.animation.sounds.iter().map(|file| (file.clone(), file.clone())).collect()
        };
        Some(matching(choices, filter))
    }

    pub(crate) fn finish_call(&mut self, call: Call, text: &str) -> Result<(), String> {
        let busy = || "Une modification est déjà en cours.".to_owned();
        match call {
            Call::Arguments => self.send_key_edit("call", json!({ "arguments": text })).then_some(()).ok_or_else(busy),
            Call::Choose { replace } => {
                let choices = self.call_choices(text).ok_or("Godot n’a pas encore listé les méthodes.")?;
                let chosen = choices.iter().find(|choice| choice.0 == text.trim()).or(choices.first()).ok_or("Rien ne correspond.")?.0.clone();
                self.take_call(&chosen, replace).then_some(()).ok_or_else(busy)
            }
        }
    }

    fn take_call(&mut self, chosen: &str, replace: bool) -> bool {
        let Some(track) = self.call_track() else { return false };
        let value = if track.kind == "method" { json!({ "method": chosen }) } else { json!({ "stream": format!("res://{chosen}") }) };
        self.send_key_edit(if replace { "call" } else { "insert" }, value)
    }

    /// The row of choices under the strip.
    pub(super) fn call_strip(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        let input = self.number_input.as_ref()?;
        let InputTarget::AnimationCall(Call::Choose { replace }) = input.target else { return None };
        let method = self.call_track()?.kind == "method";
        let muted = |text: &'static str| div().flex_none().text_color(rgb(theme::get().muted)).child(text);
        let row = strip_row().id("animation-calls").overflow_x_scroll().child(
            div()
                .flex_none()
                .w(px(180.))
                .h(theme::tall(22.))
                .px_2()
                .flex()
                .items_center()
                .rounded(crate::theme::small())
                .border_1()
                .border_color(rgb(theme::get().accent))
                .bg(rgb(theme::get().field))
                .child(div().min_w_0().truncate().child(if input.text.is_empty() {
                    (if method { "Méthode…" } else { "Son…" }).to_owned()
                } else {
                    format!("{}▏", input.text)
                })),
        );
        let Some(choices) = self.call_choices(&input.text) else {
            return Some(row.child(muted("Lecture des méthodes…")));
        };
        if choices.is_empty() {
            let none = !method && self.animation.sounds.is_empty();
            return Some(row.child(muted(if none { "Le projet n’a aucun son (wav, ogg ou mp3)." } else { "Rien ne correspond." })));
        }
        Some(row.children(choices.into_iter().take(LISTED).map(|(name, shown)| {
            theme::action(shown, true).id(format!("call-{name}")).relative().flex_none().children(self.verify_point(format!("call:{name}"), cx)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.number_input = None;
                    this.status.clear();
                    if !this.take_call(&name, replace) {
                        this.status = "Une modification est déjà en cours.".into();
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
        })))
    }

    /// The method and the arguments of the selected key, or its sound.
    pub(super) fn call_fields(&self, info: &KeyInfo, editable: bool, cx: &mut Context<Self>) -> Vec<Div> {
        let chosen = theme::control(info.text.clone(), false).relative().h(theme::tall(22.)).max_w(px(200.)).flex_none().children(self.verify_point("call-change".into(), cx)).when(
            editable,
            |button| button.on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.choose_call(true, window, cx))),
        );
        let mut fields = vec![chosen];
        if info.value_kind != "method" {
            return fields;
        }
        let input = self.number_input.as_ref().filter(|input| input.target == InputTarget::AnimationCall(Call::Arguments));
        let arguments = info.arguments.clone();
        let caption = match input {
            Some(input) if input.select_all => input.text.clone(),
            Some(input) => format!("{}▏", input.text),
            None => arguments.clone(),
        };
        fields.push(
            div()
                .relative()
                .flex_1()
                .min_w(px(120.))
                .max_w(px(420.))
                .h(theme::tall(22.))
                .px_2()
                .flex()
                .items_center()
                .rounded(crate::theme::small())
                .border_1()
                .border_color(rgb(if input.is_some() { theme::get().accent } else { theme::get().border }))
                .bg(rgb(if input.is_some_and(|input| input.select_all) { theme::get().selected } else { theme::get().field }))
                .font_family("Menlo")
                .children(self.verify_point("call-arguments".into(), cx))
                .child(div().min_w_0().truncate().child(caption))
                .when(editable, |field| {
                    field.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.number_input =
                                Some(NumberInput { target: InputTarget::AnimationCall(Call::Arguments), text: arguments.clone(), select_all: true });
                            this.status = "Des valeurs séparées par des virgules : 1.5, \"saut\", Vector2(1, 2)".into();
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }),
                    )
                }),
        );
        if !info.hint.is_empty() {
            fields.push(div().flex_none().text_color(rgb(theme::get().muted)).child(info.hint.clone()));
        }
        fields
    }

    /// What the keys of a track call, beside them, and how long each sound lasts.
    pub(super) fn call_marks(&self, track: &Track, index: usize, length: f64, cx: &mut Context<Self>) -> Vec<Div> {
        let drag = self.animation.key_drag.map_or(px(0.), |(_, offset)| offset);
        let next = |key: usize| track.keys.get(key + 1).copied().unwrap_or(length);
        track
            .labels
            .iter()
            .enumerate()
            .zip(&track.keys)
            .take(super::DRAWN_KEYS)
            .map(|((key, label), time)| {
                let selected = self.animation.selected.contains(&(index, key));
                let span = track.spans.get(key).copied();
                let color = if selected { theme::get().accent } else { theme::get().warning };
                div()
                    .absolute()
                    .top(px(3.))
                    .h(px(theme::scaled(ROW) - 7.))
                    .left(relative((time / length) as f32))
                    .ml(if selected { drag } else { px(0.) })
                    .w(relative((span.unwrap_or(next(key) - time) / length).max(0.) as f32))
                    .overflow_hidden()
                    .pl(px(9.))
                    .flex()
                    .items_center()
                    .text_size(theme::text(10.))
                    .text_color(rgb(theme::get().muted))
                    .when(span.is_some(), |mark| mark.rounded(crate::theme::small()).bg(rgba((color << 8) | 0x40)))
                    .child(div().min_w_0().truncate().child(label.clone()))
                    .children(self.point_of(format!("call:{index}:{key}"), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.select_key(index, key, event.modifiers.shift, event.position.x);
                            cx.notify();
                        }),
                    )
            })
            .collect()
    }

    /// Takes a sound dropped from Fichiers where it falls on its track.
    pub(super) fn sound_target(&self, area: Div, track: usize, cx: &mut Context<Self>) -> Div {
        area.drag_over::<ProjectFileDrag>(|style, _, _, _| style.bg(rgb(theme::get().selected))).on_drop(cx.listener(
            move |this, drag: &ProjectFileDrag, window, cx| {
                let Some(length) = this.animation.current().map(|(_, clip)| clip.length) else { return };
                let bounds = this.animation.timeline;
                let at = ((window.mouse_position().x - bounds.origin.x) / bounds.size.width.max(px(1.))).clamp(0., 1.) as f64;
                this.animation.track = Some(track);
                this.animation.clear_keys();
                if !this.send_key_edit("insert", json!({ "stream": drag.resource_path(), "time": at * length })) {
                    this.status = "Les clés de cette animation sont en lecture seule.".into();
                }
                cx.notify();
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_choice_by_its_words() {
        let choices = || ["sons/pas.wav", "sons/porte.ogg", "musique/theme.mp3"].map(|name| (name.to_owned(), String::new())).to_vec();
        let names = |filter: &str| matching(choices(), filter).into_iter().map(|choice| choice.0).collect::<Vec<_>>();
        assert_eq!(names("SONS p"), ["sons/pas.wav", "sons/porte.ogg"]);
        assert_eq!(names("ogg sons"), ["sons/porte.ogg"]);
        assert_eq!((names("").len(), names("rien").len()), (3, 0));
    }
}
