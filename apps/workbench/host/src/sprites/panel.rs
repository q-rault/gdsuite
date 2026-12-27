//! The SpriteFrames panel: the animations on the left, the frames of the shown
//! one in the middle, and on the right the frame that plays, large.

use super::{Change, Field, FrameDrag, Shot};
use crate::files::ProjectFileDrag;
use crate::inspector::{InputTarget, NumberInput};
use crate::{Workbench, icons, layout::Panel, theme};
use gpui::{Context, Div, MouseButton, MouseDownEvent, div, prelude::*, px, rgb, rgba};

const CLIPS: f32 = 196.;
const PREVIEW: f32 = 190.;
/// The side of a frame before the user zooms.
const FRAME: f32 = 72.;
const LOOPS: [(&str, &str); 3] = [("Loop", "Jouée une fois : cliquer pour la répéter"), ("Loop", "Répétée : cliquer pour un aller-retour"), ("PingPongLoop", "Aller-retour : cliquer pour la jouer une fois")];

impl Workbench {
    pub(crate) fn sprite_frames_button(&self, cx: &mut Context<Self>) -> Option<Div> {
        let shown = self.panel_shown(Panel::SpriteFrames);
        (shown || self.sprite_node().is_some()).then(|| {
            theme::control("SpriteFrames", shown)
                .relative()
                .flex_none()
                .h(theme::tall(23.))
                .text_size(theme::text(11.))
                .children(self.property_point("sprites:open".into(), cx))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.toggle_panel(Panel::SpriteFrames, cx)))
        })
    }

    /// A button with Godot's icon. It only dims when it has nothing to do.
    #[allow(clippy::too_many_arguments)]
    fn sprite_icon(&self, icon: &str, hint: &'static str, point: &str, enabled: bool, on: bool, cx: &mut Context<Self>, act: fn(&mut Self, &mut Context<Self>)) -> gpui::Stateful<Div> {
        let palette = theme::get();
        div()
            .id(format!("sprites-{point}"))
            .relative()
            .flex_none()
            .size(theme::tall(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::small())
            .when(on, |button| button.bg(rgb(palette.selected)))
            .child(theme::icon(icon, if enabled { palette.text } else { palette.disabled }).size(px(14.)))
            .tooltip(theme::hint(hint))
            .children(self.property_point(format!("sprites:{point}"), cx))
            .when(enabled, |button| {
                button.cursor_pointer().hover(|style| style.bg(rgb(palette.hover))).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.number_input = None;
                        act(this, cx);
                        cx.notify();
                    }),
                )
            })
    }

    /// The part of the image that a frame shows, as large as it can in a square.
    fn frame_picture(&self, frame: &Shot, side: f32) -> Div {
        let square = div().relative().flex_none().size(px(side)).overflow_hidden();
        let [left, top, width, height] = frame.region.map(|value| value as f32);
        let Some(picture) = self.sprites.pictures.get(&frame.picture).filter(|_| width > 0. && height > 0.) else { return square };
        let scale = side / width.max(height);
        let whole = gpui::img(picture.shown.clone())
            .absolute()
            .left(px(-left * scale))
            .top(px(-top * scale))
            .w(px(picture.size[0] as f32 * scale))
            .h(px(picture.size[1] as f32 * scale));
        let (width, height) = (width * scale, height * scale);
        square.child(div().absolute().left(px((side - width) / 2.)).top(px((side - height) / 2.)).w(px(width)).h(px(height)).overflow_hidden().child(whole))
    }

    pub(crate) fn sprite_frames_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let sprites = &self.sprites;
        let some = sprites.shown().is_some_and(|clip| !clip.frames.is_empty());
        let playing = sprites.play.as_ref().map(|play| play.backwards);
        let play = theme::tool_group()
            .child(self.sprite_icon("PlayStartBackwards", "Jouer à l’envers depuis la fin (⇧A)", "play:back:end", some, false, cx, |this, cx| this.play_sprite(true, true, cx)))
            .child(self.sprite_icon("PlayBackwards", "Jouer à l’envers (A)", "play:back", some, playing == Some(true), cx, |this, cx| this.play_sprite(true, false, cx)))
            .child(self.sprite_icon(icons::STOP, "Arrêter (S)", "stop", playing.is_some(), false, cx, |this, _| this.stop_sprite()))
            .child(self.sprite_icon("PlayStart", "Jouer depuis le début (⇧D)", "play:start", some, false, cx, |this, cx| this.play_sprite(false, true, cx)))
            .child(self.sprite_icon(icons::PLAY, "Jouer (D)", "play", some, playing == Some(false), cx, |this, cx| this.play_sprite(false, false, cx)));
        let zoom = theme::tool_group()
            .child(self.tile_button("−", "sprites:zoom:out".into(), false, cx, |this| this.zoom_frames(1. / 1.25)))
            .child(self.tile_button("+", "sprites:zoom:in".into(), false, cx, |this| this.zoom_frames(1.25)));
        let message = |text: &str| div().p_2().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(text.to_owned());
        let body = if self.sprite_node().is_none() {
            message("Sélectionnez un AnimatedSprite2D ou un AnimatedSprite3D pour dessiner ses animations.")
        } else if sprites.path.is_none() {
            // Godot answers in a moment.
            div()
        } else if !sprites.present {
            message("Ce nœud n’a pas encore de SpriteFrames.").flex().flex_col().items_start().gap_2().child(self.tile_button(
                "Créer un SpriteFrames",
                "sprites:create".into(),
                false,
                cx,
                |this| {
                    if let Err(error) = this.new_resource("sprite_frames", "SpriteFrames") {
                        this.status = error;
                    }
                },
            ))
        } else {
            div().flex_1().min_h_0().flex().child(self.sprite_clips(cx)).child(self.sprite_strip(cx)).child(self.sprite_preview(cx))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.field))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.sprites.active = true))
            .child(self.pane_header(Panel::SpriteFrames, "", Some([play, zoom]), cx))
            .child(body)
    }

    fn zoom_frames(&mut self, by: f32) {
        self.sprites.zoom = Some((self.sprites.zoom.unwrap_or(1.) * by).clamp(0.4, 6.));
    }

    fn sprite_clips(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let sprites = &self.sprites;
        let editable = sprites.editable();
        let clip = sprites.shown();
        let tools = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .p_1()
            .child(self.sprite_icon(icons::ADD, "Nouvelle animation", "clip:add", editable, false, cx, |this, _| this.change_sprite(Change::AddClip)))
            .child(self.sprite_icon(icons::DUPLICATE, "Dupliquer l’animation", "clip:duplicate", editable && clip.is_some(), false, cx, |this, _| {
                if let Some(clip) = this.sprites.clip.clone() {
                    this.change_sprite(Change::DuplicateClip(clip));
                }
            }))
            .child(self.sprite_icon(icons::RENAME, "Renommer l’animation", "clip:rename", editable && clip.is_some(), false, cx, |this, _| this.name_clip()))
            .child(self.sprite_icon(icons::REMOVE, "Supprimer l’animation", "clip:remove", editable && clip.is_some(), false, cx, |this, _| {
                this.sprites.on_clips = true;
                this.remove_sprites();
            }))
            .children(clip.map(|clip| {
                let auto = sprites.autoplay == clip.name;
                self.sprite_icon("AutoPlay", "Jouer cette animation dès que la scène s’ouvre", "clip:auto", editable, auto, cx, |this, _| {
                    let clip = this.sprites.clip.clone().unwrap_or_default();
                    let wanted = if this.sprites.autoplay == clip { String::new() } else { clip };
                    if let Err(error) = this.edit_property("autoplay", wanted.into()) {
                        this.status = error;
                    }
                })
            }))
            .children(clip.map(|clip| {
                let (icon, hint) = LOOPS[clip.looped.clamp(0, 2) as usize];
                self.sprite_icon(icon, hint, "clip:loop", editable, clip.looped != 0, cx, |this, _| {
                    if let Some((name, looped)) = this.sprites.shown().map(|clip| (clip.name.clone(), clip.looped)) {
                        this.change_sprite(Change::Looped(name, looped + 1));
                    }
                })
            }));
        let speed = clip.map(|clip| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .px_2()
                .pb_1()
                .child(div().flex_1().text_color(rgb(palette.muted)).child("Images/s"))
                .child(self.property_field(InputTarget::Sprite(Field::Speed), "", crate::properties::short(clip.speed), editable, "sprites:speed".into(), cx))
        });
        let filter = sprites.filter.to_lowercase();
        let naming = self.number_input.as_ref().filter(|input| input.target == InputTarget::Sprite(Field::ClipName)).map(|input| input.text.clone());
        let rows: Vec<_> = sprites
            .clips
            .iter()
            .filter(|clip| clip.name.to_lowercase().contains(&filter))
            .map(|clip| {
                let chosen = sprites.clip.as_ref() == Some(&clip.name);
                let (name, count) = (clip.name.clone(), clip.frames.len());
                let label = match naming.clone().filter(|_| chosen) {
                    Some(text) => self.property_field(InputTarget::Sprite(Field::ClipName), "", text, true, "sprites:name".into(), cx),
                    None => div().flex_1().min_w_0().truncate().child(name.clone()),
                };
                div()
                    .id(format!("sprites-clip-{name}"))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .h(theme::tall(24.))
                    .px_2()
                    .cursor_pointer()
                    .when(chosen, |row| row.bg(rgb(palette.selected)))
                    .hover(|style| style.bg(rgb(palette.hover)))
                    .children(self.property_point(format!("sprites:clip:{name}"), cx))
                    .child(label)
                    .children((sprites.autoplay == name).then(|| theme::icon("AutoPlay", palette.muted).size(px(12.))))
                    .child(div().flex_none().text_color(rgb(palette.muted)).child(count.to_string()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            window.focus(&this.focus, cx);
                            this.sprites.on_clips = true;
                            if this.sprites.clip.as_ref() != Some(&name) {
                                this.stop_sprite();
                                this.sprites.clip = Some(name.clone());
                                this.sprites.chosen.clear();
                                this.number_input = None;
                            }
                            if event.click_count == 2 {
                                this.name_clip();
                            }
                            cx.notify();
                        }),
                    )
            })
            .collect();
        div()
            .w(px(theme::wide(CLIPS)))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(palette.border))
            .text_size(theme::text(11.))
            .child(tools)
            .children(speed)
            .children((sprites.clips.len() > 6 || !filter.is_empty()).then(|| {
                div().flex().flex_none().px_2().pb_1().child(self.property_field(InputTarget::Sprite(Field::Filter), "Filtrer", sprites.filter.clone(), true, "sprites:filter".into(), cx))
            }))
            .child(div().id("sprites-clips").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().children(rows))
    }

    fn name_clip(&mut self) {
        if self.sprites.editable()
            && let Some(text) = self.sprites.clip.clone()
        {
            self.number_input = Some(NumberInput { target: InputTarget::Sprite(Field::ClipName), text, select_all: true });
        }
    }

    /// The frames of the shown animation.
    fn sprite_strip(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let sprites = &self.sprites;
        let editable = sprites.editable() && sprites.shown().is_some();
        let some = editable && !sprites.chosen.is_empty();
        let frames = sprites.shown().map_or(&[][..], |clip| &clip.frames);
        let duration = frames.get(sprites.at()).filter(|_| !sprites.chosen.is_empty()).map(|frame| frame.duration);
        let tools = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(2.))
            .p_1()
            .child(self.sprite_icon("Load", "Ajouter des images du projet", "add", editable, false, cx, |this, cx| this.choose_pictures(false, cx)))
            .child(self.sprite_icon("SpriteSheet", "Découper une planche d’images", "sheet", editable, false, cx, |this, cx| this.choose_pictures(true, cx)))
            .child(theme::separator())
            .child(self.sprite_icon(icons::COPY, "Copier les images choisies", "copy", some, false, cx, |this, _| {
                this.sprites.on_clips = false;
                if let Err(error) = this.copy_sprites() {
                    this.status = error;
                }
            }))
            .child(self.sprite_icon("ActionPaste", "Coller", "paste", editable && sprites.copied.is_some(), false, cx, |this, _| this.paste_sprites()))
            .child(theme::separator())
            .child(self.sprite_icon("InsertBefore", "Insérer une image vide avant (⌥←)", "empty:before", editable, false, cx, |this, _| this.insert_empty(false)))
            .child(self.sprite_icon("InsertAfter", "Insérer une image vide après (⌥→)", "empty:after", editable, false, cx, |this, _| this.insert_empty(true)))
            .child(theme::separator())
            .child(self.sprite_icon("MoveLeft", "Reculer les images choisies (⌘←)", "move:left", some, false, cx, |this, _| this.move_frames(false)))
            .child(self.sprite_icon("MoveRight", "Avancer les images choisies (⌘→)", "move:right", some, false, cx, |this, _| this.move_frames(true)))
            .child(self.sprite_icon(icons::REMOVE, "Retirer les images choisies", "remove", some, false, cx, |this, _| {
                this.sprites.on_clips = false;
                this.remove_sprites();
            }))
            .children(duration.map(|duration| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .pl_2()
                    .child(div().text_color(rgb(palette.muted)).child("Durée ×"))
                    .child(div().flex().w(px(64.)).child(self.property_field(InputTarget::Sprite(Field::Duration), "", crate::properties::short(duration), editable, "sprites:duration".into(), cx)))
            }));
        let side = FRAME * sprites.zoom.unwrap_or(1.);
        let cells: Vec<_> = frames.iter().enumerate().map(|(index, frame)| self.sprite_cell(index, frame, side, cx)).collect();
        let empty = frames.is_empty().then(|| {
            let text = if sprites.shown().is_some() {
                "Glissez ici des images depuis Fichiers. Avec ⌘, une planche se découpe."
            } else {
                "Créez une animation avec +."
            };
            div().p_2().text_color(rgb(palette.muted)).child(crate::keys::label(text))
        });
        let highlight = |style: gpui::StyleRefinement| style.bg(rgb(theme::get().selected));
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .text_size(theme::text(11.))
            .children((!sprites.readonly.is_empty()).then(|| div().flex_none().p_1().text_color(rgb(palette.warning)).child(sprites.readonly.clone())))
            .child(tools)
            .child(
                div()
                    .id("sprites-frames")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .drag_over::<ProjectFileDrag>(move |style, _, _, _| highlight(style))
                    .on_drop(cx.listener(|this, drag: &ProjectFileDrag, window, cx| {
                        this.drop_pictures(&[drag.resource_path()], None, crate::keys::command(window.modifiers()));
                        cx.notify();
                    }))
                    .on_drop(cx.listener(|this, drag: &FrameDrag, _, cx| {
                        let count = this.sprites.shown().map_or(0, |clip| clip.frames.len());
                        this.drop_frame(*drag, count);
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.sprites.on_clips = false;
                            this.stop_sprite();
                            this.sprites.chosen.clear();
                            cx.notify();
                        }),
                    )
                    .children(self.property_point("sprites:drop".into(), cx))
                    .children(empty)
                    .child(div().flex().flex_wrap().gap_1().p_1().children(cells)),
            )
    }

    fn sprite_cell(&self, index: usize, frame: &Shot, side: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::get();
        let chosen = self.sprites.chosen.contains(&index);
        let label = match (frame.label.is_empty(), frame.duration == 1.) {
            (true, _) if frame.picture.is_empty() => format!("{index} : vide"),
            (_, true) => index.to_string(),
            (_, false) => format!("{index}   ×{}", crate::properties::short(frame.duration)),
        };
        let highlight = |style: gpui::StyleRefinement| style.border_color(rgb(theme::get().accent)).bg(rgb(theme::get().selected));
        div()
            .id(("sprites-frame", index))
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .items_center()
            .p(px(3.))
            .rounded(theme::small())
            .border_1()
            .border_color(if chosen { rgb(palette.accent) } else { rgba(0) })
            .bg(rgb(if chosen { palette.selected } else { palette.control }))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(palette.hover)))
            .when(!frame.label.is_empty(), |cell| cell.tooltip(theme::hint(frame.label.clone())))
            .children(self.property_point(format!("sprites:frame:{index}"), cx))
            .child(self.frame_picture(frame, side))
            .child(div().h(theme::tall(15.)).max_w(px(side)).truncate().text_size(theme::text(10.)).text_color(rgb(palette.muted)).child(label.clone()))
            .on_drag(FrameDrag(index), move |_, _, _, cx| cx.new(|_| crate::workspaces::DragLabel(format!("Image {label}").into())))
            .drag_over::<FrameDrag>(move |style, _, _, _| highlight(style))
            .drag_over::<ProjectFileDrag>(move |style, _, _, _| highlight(style))
            .on_drop(cx.listener(move |this, drag: &FrameDrag, _, cx| {
                cx.stop_propagation();
                this.drop_frame(*drag, index);
                cx.notify();
            }))
            .on_drop(cx.listener(move |this, drag: &ProjectFileDrag, window, cx| {
                cx.stop_propagation();
                this.drop_pictures(&[drag.resource_path()], Some(index), crate::keys::command(window.modifiers()));
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    cx.stop_propagation();
                    this.number_input = None;
                    this.stop_sprite();
                    this.sprites.on_clips = false;
                    let chosen = &mut this.sprites.chosen;
                    if event.modifiers.shift {
                        let from = chosen.first().copied().unwrap_or(index);
                        *chosen = if from <= index { (from..=index).collect() } else { (index..=from).rev().collect() };
                    } else if crate::keys::command(event.modifiers) {
                        if chosen.contains(&index) { chosen.retain(|frame| *frame != index) } else { chosen.push(index) }
                    } else if !chosen.contains(&index) {
                        // A chosen frame stays so with the others: they may all be dragged.
                        *chosen = vec![index];
                    }
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                let modifiers = event.modifiers();
                if !modifiers.shift && !crate::keys::command(modifiers) {
                    this.sprites.chosen = vec![index];
                    cx.notify();
                }
            }))
    }

    /// A frame, with the others when it is one of the chosen ones, goes before the one at `to`.
    fn drop_frame(&mut self, drag: FrameDrag, to: usize) {
        let frames = if self.sprites.chosen.contains(&drag.0) { self.sprites.chosen.clone() } else { vec![drag.0] };
        if frames != [to]
            && let Some(clip) = self.sprites.clip.clone()
        {
            self.change_sprite(Change::Move { clip, frames, to });
        }
    }

    fn sprite_preview(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let side = theme::wide(PREVIEW) - 16.;
        let frames = self.sprites.shown().map_or(&[][..], |clip| &clip.frames);
        let at = self.sprites.at();
        let place = (!frames.is_empty()).then(|| format!("Image {at} · {} au total", frames.len()));
        div()
            .w(px(theme::wide(PREVIEW)))
            .h_full()
            .flex_none()
            .overflow_hidden()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .p_2()
            .border_l_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.window))
            .text_size(theme::text(11.))
            .text_color(rgb(palette.muted))
            .children(self.property_point("sprites:preview".into(), cx))
            // Above the image, which a low panel cuts.
            .children(place)
            .children(frames.get(at).filter(|frame| !frame.label.is_empty()).map(|frame| div().flex_none().w_full().text_center().truncate().child(frame.label.clone())))
            .children(frames.get(at).map(|frame| self.frame_picture(frame, side)))
    }
}
