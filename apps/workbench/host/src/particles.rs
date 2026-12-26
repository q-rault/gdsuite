//! The tools of 2D particles, above the view: to play them and start them
//! again, to find the area they need, to make them start from the pixels of an
//! image, and to convert them for the other processor. Godot does the work;
//! the host writes the scene.

use crate::system::PathText as _;
use crate::document::CanvasNode;
use crate::files::ProjectFileDrag;
use crate::inspector::InputTarget;
use crate::messages::Flow;
use crate::{Workbench, icons, theme};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb};
use serde::Deserialize;
use serde_json::json;

/// Which way particles go from the pixels of a mask.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Direction {
    #[default]
    None,
    /// Only from the border of the drawing.
    Outward,
    /// The red and green of another image.
    Image,
}

impl Direction {
    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Outward => "outward",
            Self::Image => "image",
        }
    }
}

/// The image particles start from, and how.
struct Mask {
    image: Option<String>,
    normals: Option<String>,
    border: bool,
    direction: Direction,
    centered: bool,
    colors: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self { image: None, normals: None, border: false, direction: Direction::None, centered: true, colors: false }
    }
}

#[derive(Default)]
pub(crate) struct Particles {
    shown: bool,
    paused: bool,
    masking: bool,
    mask: Mask,
    /// How long to look for the area, or none for the life of a particle.
    seconds: Option<f64>,
    /// What Godot has not answered yet.
    pending: Option<u64>,
    /// Whether that is the area.
    measuring: bool,
}

/// Where the particles went, in the space of their node.
#[derive(Deserialize)]
pub(crate) struct Area {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    area: [f64; 4],
}

/// The points of a mask: lines of the node, or a material in a scene of its own.
#[derive(Deserialize)]
pub(crate) struct Masked {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    node: Option<CanvasNode>,
    #[serde(default)]
    file: String,
    #[serde(default)]
    resource: String,
    #[serde(default)]
    donor: String,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    order: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct Converted {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    node: Option<crate::document::Converted>,
}

impl Workbench {
    /// The selected particles and their class.
    fn particle_node(&self) -> Option<(&str, &str)> {
        let [path] = self.selected_paths.as_slice() else { return None };
        let row = self.nodes.iter().find(|row| &row.path == path)?;
        matches!(row.class.as_str(), "GPUParticles2D" | "CPUParticles2D").then_some((path, row.class.as_str()))
    }

    /// Asks Godot for something about the selected particles.
    fn ask_particles(&mut self, command: &str, mut payload: serde_json::Value) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() || self.particles.pending.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let path = self.particle_node().map(|(path, _)| path.to_owned()).ok_or("Sélectionnez un nœud de particules.")?;
        let request = self.properties.next_request();
        payload["request"] = request.into();
        payload["path"] = path.into();
        self.send_command(&format!("{command} {payload}")).map_err(|error| error.to_string())?;
        self.particles.pending = Some(request);
        self.particles.measuring = command == "particles_area";
        Ok(())
    }

    fn try_particles(&mut self, act: impl FnOnce(&mut Self) -> Result<(), String>) {
        if let Err(error) = act(self) {
            self.status = error;
        }
    }

    pub(crate) fn restart_particles(&mut self) -> bool {
        let Some((path, _)) = self.particle_node() else { return false };
        let command = format!("particles_restart {}", json!(path));
        self.send(&command);
        if self.particles.paused {
            self.pause_particles();
        }
        true
    }

    fn pause_particles(&mut self) {
        self.particles.paused = !self.particles.paused;
        self.send(&format!("particles_pause {}", u8::from(self.particles.paused)));
    }

    /// How long to look: a little more than the life of a particle, as Godot proposes.
    fn particle_seconds(&self) -> f64 {
        let life = self.find_property("lifetime").and_then(|life| life.value.as_f64()).unwrap_or(1.);
        self.particles.seconds.unwrap_or((life.trunc() + 1.).max(1.)).clamp(0.1, 25.)
    }

    pub(crate) fn finish_particle_seconds(&mut self, text: &str) -> Result<(), String> {
        let value = crate::numbers::evaluate(text).filter(|value| (0.1..=25.).contains(value)).ok_or("Entrez une durée entre 0,1 et 25 secondes.")?;
        self.particles.seconds = Some(value);
        Ok(())
    }

    fn measure_particles(&mut self) -> Result<(), String> {
        let seconds = self.particle_seconds();
        self.ask_particles("particles_area", json!({ "seconds": seconds }))?;
        self.status = format!("Godot suit les particules pendant {} s…", crate::properties::short(seconds));
        Ok(())
    }

    fn apply_mask(&mut self) -> Result<(), String> {
        let Mask { image, normals, border, direction, centered, colors } = &self.particles.mask;
        let image = image.as_ref().ok_or("Choisissez d’abord une image.")?;
        if *direction == Direction::Image && normals.is_none() {
            return Err("Choisissez l’image des directions.".into());
        }
        let payload = json!({ "image": image, "normals": normals, "border": border, "direction": direction.key(), "centered": centered, "colors": colors });
        self.ask_particles("particles_mask", payload)
    }

    /// The answer of a request that was still awaited.
    fn answered(&mut self, request: u64) -> bool {
        self.particles.pending.take_if(|pending| *pending == request).is_some()
    }

    pub(crate) fn on_particles_area(&mut self, message: Area, cx: &mut Context<Self>) -> Flow {
        if !self.answered(message.request) {
            return Flow::Break(None);
        }
        let result = match message.error {
            Some(error) => Err(error),
            None if message.area[2] <= 0. || message.area[3] <= 0. => Err("Aucune particule n’est apparue pendant ce temps.".into()),
            None => self.edit_property("visibility_rect", json!(message.area)),
        };
        self.try_particles(|_| result);
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_particles_mask(&mut self, message: Masked, cx: &mut Context<Self>) -> Flow {
        let Masked { request, error, node, file, resource, donor, names, order } = message;
        if !self.answered(request) {
            return Flow::Break(None);
        }
        let change = match (error, node) {
            (Some(error), _) => Err(error),
            (None, Some(node)) => self.document.set_canvas_properties(&[node], &self.selected_paths),
            (None, None) => self.document.mask_particles(&self.scene, &file, &resource, &donor, &names, &order, &self.selected_paths),
        };
        self.try_particles(|this| this.stage_edit(change?));
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_particles_converted(&mut self, message: Converted, cx: &mut Context<Self>) -> Flow {
        if !self.answered(message.request) {
            return Flow::Break(None);
        }
        let change = match (message.error, message.node) {
            (Some(error), _) => Err(error),
            (None, Some(node)) => self.document.convert_particles(&self.scene, &node),
            (None, None) => Err("Godot n’a pas pu convertir ces particules.".into()),
        };
        self.try_particles(|this| this.stage_edit(change?));
        cx.notify();
        Flow::Continue(())
    }

    /// Forgets what Godot had not answered, such as after a reload.
    pub(crate) fn drop_particle_requests(&mut self) {
        self.particles.pending = None;
    }

    /// The button of the view's header, for a node of particles.
    pub(crate) fn particles_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (_, class) = self.particle_node()?;
        Some(
            theme::icon_control(if class == "GPUParticles2D" { "GPUParticles2D" } else { "CPUParticles2D" }, self.particles.shown)
                .id("particles")
                .relative()
                .tooltip(theme::hint("Outils des particules"))
                .children(self.property_point("particles:open".into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.particles.shown = !this.particles.shown;
                        cx.notify();
                    }),
                ),
        )
    }

    /// The tools, above the view.
    pub(crate) fn particles_panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (_, class) = self.particle_node().filter(|_| self.particles.shown)?;
        let state = &self.particles;
        let gpu = class == "GPUParticles2D";
        let muted = rgb(theme::get().muted);
        let row = || div().flex().flex_wrap().items_center().gap_2();
        let material = self.find_property("process_material").is_none_or(|material| material.choices.is_empty());
        let tools = row()
            .child(
                theme::tool_group()
                    .child(self.particle_icon(if state.paused { icons::PLAY } else { icons::PAUSE }, if state.paused { "Jouer" } else { "Mettre en pause" }, "pause", cx, Self::pause_particles))
                    .child(self.particle_icon(icons::RELOAD, "Relancer l’émission · ⌃R", "restart", cx, |this| _ = this.restart_particles())),
            )
            .children(gpu.then(|| {
                theme::tool_group()
                    .child(self.tile_button(if state.measuring && state.pending.is_some() { "Calcul…" } else { "Calculer la zone visible" }, "particles:area".into(), false, cx, |this| this.try_particles(Self::measure_particles)))
                    .child(div().flex().w(px(theme::wide(72.))).child(self.property_field(
                        InputTarget::ParticleSeconds,
                        "s",
                        crate::properties::short(self.particle_seconds()),
                        true,
                        "particles:seconds".into(),
                        cx,
                    )))
            }))
            .child(self.tile_button("Émettre depuis une image", "particles:mask".into(), state.masking, cx, |this| this.particles.masking = !this.particles.masking))
            .child(self.tile_button(if gpu { "Convertir en CPUParticles2D" } else { "Convertir en GPUParticles2D" }, "particles:convert".into(), false, cx, |this| {
                this.try_particles(|this| this.ask_particles("particles_convert", json!({})));
            }));
        let missing = (gpu && !material).then(|| {
            row().child(div().text_color(muted).child("Sans matériau, ces particules ne bougent pas.")).child(self.tile_button(
                "Créer un ParticleProcessMaterial",
                "particles:material".into(),
                true,
                cx,
                |this| this.try_particles(|this| this.new_resource("process_material", "ParticleProcessMaterial")),
            ))
        });
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap_2()
                .p_2()
                .bg(rgb(theme::get().chrome))
                .text_size(theme::text(11.))
                .child(tools)
                .children(missing)
                .children((state.masking && (!gpu || material)).then(|| self.mask_settings(cx))),
        )
    }

    fn particle_icon(&self, icon: &'static str, hint: &'static str, id: &'static str, cx: &mut Context<Self>, act: fn(&mut Self)) -> impl IntoElement + use<> {
        theme::icon_control(icon, false).id(id).size(theme::tall(24.)).relative().tooltip(theme::hint(hint)).children(self.property_point(format!("particles:{id}"), cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                act(this);
                cx.notify();
            }),
        )
    }

    fn mask_settings(&self, cx: &mut Context<Self>) -> Div {
        let Mask { image, normals, border, direction, centered, colors } = &self.particles.mask;
        let (border, direction) = (*border, *direction);
        let muted = rgb(theme::get().muted);
        let label = |text: &'static str| div().flex_none().text_color(muted).child(text);
        let group = |text: &'static str| theme::tool_group().child(label(text));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(self.mask_file("Image", image.as_deref(), false, cx))
            .child(
                group("Pixels")
                    .child(self.tile_button("Tous", "particles:solid".into(), !border, cx, |this| {
                        let mask = &mut this.particles.mask;
                        mask.border = false;
                        if mask.direction == Direction::Outward {
                            mask.direction = Direction::None;
                        }
                    }))
                    .child(self.tile_button("Le bord", "particles:border".into(), border, cx, |this| this.particles.mask.border = true)),
            )
            .child(
                group("Direction")
                    .child(self.tile_button("Aucune", "particles:direction:none".into(), direction == Direction::None, cx, |this| this.particles.mask.direction = Direction::None))
                    // Only a border has an outside.
                    .children(border.then(|| self.tile_button("Vers l’extérieur", "particles:direction:outward".into(), direction == Direction::Outward, cx, |this| this.particles.mask.direction = Direction::Outward)))
                    .child(self.tile_button("D’une image", "particles:direction:image".into(), direction == Direction::Image, cx, |this| this.particles.mask.direction = Direction::Image)),
            )
            .children((direction == Direction::Image).then(|| self.mask_file("Directions", normals.as_deref(), true, cx)))
            .child(self.tile_button("Centrer", "particles:centered".into(), *centered, cx, |this| this.particles.mask.centered = !this.particles.mask.centered))
            .child(self.tile_button("Couleurs de l’image", "particles:colors".into(), *colors, cx, |this| this.particles.mask.colors = !this.particles.mask.colors))
            .child(self.tile_button("Appliquer", "particles:apply".into(), image.is_some(), cx, |this| this.try_particles(Self::apply_mask)))
    }

    /// A place for an image of the project: dropped from Fichiers, or chosen by a click.
    fn mask_file(&self, label: &'static str, file: Option<&str>, normals: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::get();
        let name = file.map_or("Glissez une image ici".to_owned(), |file| file.rsplit('/').next().unwrap_or(file).to_owned());
        let point = if normals { "particles:normals" } else { "particles:image" };
        div()
            .id(point)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(theme::tall(24.))
            .max_w(px(theme::wide(220.)))
            .px_2()
            .rounded(theme::small())
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.field))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(palette.hover)))
            .children(self.property_point(point.into(), cx))
            .child(div().flex_none().text_color(rgb(palette.muted)).child(label))
            .child(div().min_w_0().truncate().child(name))
            .drag_over::<ProjectFileDrag>(|style, _, _, _| style.border_color(rgb(theme::get().accent)))
            .on_drop(cx.listener(move |this, drag: &ProjectFileDrag, _, cx| {
                this.set_mask_file(drag.resource_path(), normals);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, _, cx| {
                    let answer = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Ouvrir".into()) });
                    cx.spawn(async move |entity, cx| {
                        let Ok(Ok(Some(paths))) = answer.await else { return };
                        let _ = entity.update(cx, |this, cx| {
                            match paths.first().and_then(|path| path.strip_prefix(this.files.root()).ok()) {
                                Some(path) => this.set_mask_file(format!("res://{}", path.slashed()), normals),
                                None => this.status = "Cette image n’est pas dans le projet ouvert.".into(),
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }),
            )
    }

    fn set_mask_file(&mut self, file: String, normals: bool) {
        let mask = &mut self.particles.mask;
        *(if normals { &mut mask.normals } else { &mut mask.image }) = Some(file);
    }

    pub(crate) fn particles_paused(&self) -> bool {
        self.particles.paused
    }

    /// Whether Godot answered every request, for the tests.
    pub(crate) fn particles_settled(&self) -> bool {
        self.particles.pending.is_none()
    }
}
