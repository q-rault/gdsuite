//! The Animation panel: the players of the open scene, their clips and keys,
//! and a preview that Godot samples track by track. The preview never edits
//! the scene. Godot restores the previous pose when it stops.

use crate::inspector::{InputTarget, NumberInput};
use crate::{Workbench, layout::Panel, theme};
use gpui::{
    Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, div,
    prelude::*, px, relative, rgb,
};
use serde::Deserialize;
use std::sync::Arc;

pub mod calls;
pub mod curves;
pub use calls::MethodChoice;
use std::time::{Duration, Instant};

const NAME_COLUMN: f32 = 230.;
const ROW: f32 = 22.;
/// Keys drawn per track. Godot reports up to 1,000.
const DRAWN_KEYS: usize = 400;

#[derive(Clone, Debug, Deserialize)]
pub struct Player {
    pub path: String,
    pub autoplay: String,
    pub animations: Vec<Clip>,
    #[serde(default)]
    pub libraries: Vec<LibraryInfo>,
}

/// An animation library of a player, and its id when the open scene saves it.
#[derive(Clone, Debug, Deserialize)]
pub struct LibraryInfo {
    pub name: String,
    pub resource: Option<String>,
}

/// A kind of track to add: its type, its label and its property.
type TrackChoice = (&'static str, &'static str, &'static str);

impl Player {
    /// The library that receives new animations: the default one if the scene saves it.
    fn new_clip_library(&self) -> Option<&LibraryInfo> {
        let saved = || self.libraries.iter().filter(|library| library.resource.is_some());
        saved().find(|library| library.name.is_empty()).or_else(|| saved().next())
    }

    /// A free name for a new animation in a library, from a base name.
    fn free_name(&self, library: &str, base: &str) -> String {
        let taken = |name: &str| {
            let full = if library.is_empty() { name.to_owned() } else { format!("{library}/{name}") };
            self.animations.iter().any(|clip| clip.name == full)
        };
        (1..)
            .map(|index| if index == 1 { base.to_owned() } else { format!("{base}_{index}") })
            .find(|name| !taken(name))
            .unwrap()
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Clip {
    pub name: String,
    pub length: f64,
    #[serde(rename = "loop")]
    pub looped: bool,
    /// None, linear or ping-pong, as Godot numbers them.
    #[serde(default)]
    pub loop_mode: u8,
    #[serde(default)]
    pub library: String,
    #[serde(default)]
    pub library_resource: Option<String>,
    #[serde(default)]
    pub step: f64,
    /// The id of this Animation inside the open scene file, when it is saved there.
    #[serde(default)]
    pub resource: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Track {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub keys: Vec<f64>,
    pub previewed: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Godot's interpolation mode: nearest, linear, cubic, linear angle, cubic angle.
    #[serde(default = "linear")]
    pub interp: u8,
    #[serde(default = "yes")]
    pub loop_wrap: bool,
    /// A Bézier key's value, in handle and out handle, as Godot reports them.
    #[serde(default)]
    pub curve: Vec<[f64; 5]>,
    /// A Bézier key's handle mode: free, linear, balanced or mirrored.
    #[serde(default)]
    pub modes: Vec<i64>,
    /// What each key calls or plays, and how long each sound lasts.
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub spans: Vec<f64>,
    /// Whether a sound follows the weight of its animation in a mix.
    #[serde(default)]
    pub blend: bool,
}

fn yes() -> bool {
    true
}

fn linear() -> u8 {
    1
}

/// A numeric setting of the open animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClipSetting {
    Length,
    Step,
}

impl ClipSetting {
    pub fn key(self) -> &'static str {
        match self {
            ClipSetting::Length => "length",
            ClipSetting::Step => "step",
        }
    }
}

/// What the name field of the Animation strip does when it is validated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClipName {
    New,
    Rename,
    Duplicate,
}

const LOOP_MODES: [&str; 3] = ["Aucune", "Boucle", "Ping-pong"];

const INTERPOLATIONS: [&str; 5] = ["Proche", "Linéaire", "Cubique", "Angle linéaire", "Angle cubique"];

impl Track {
    fn kind_label(&self) -> &'static str {
        match self.kind.as_str() {
            "value" => "Valeur",
            "position" => "Position",
            "rotation" => "Rotation",
            "scale" => "Échelle",
            "blend_shape" => "Forme",
            "method" => "Méthode",
            "bezier" => "Bézier",
            "audio" => "Son",
            "animation" => "Animation",
            _ => "Piste",
        }
    }

    fn interpolated(&self) -> bool {
        matches!(self.kind.as_str(), "value" | "position" | "rotation" | "scale" | "blend_shape")
    }
}

/// One track's keys before and after an edit, as Godot writes them.
#[derive(Clone, Debug, Deserialize)]
pub struct KeyEdit {
    pub track: usize,
    pub before: String,
    pub after: String,
}

/// The selected key as Godot describes it. Rotations come as Euler degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyInfo {
    pub track: usize,
    pub key: usize,
    pub time: f64,
    /// number, degrees, bool, bezier, method, audio or text.
    pub value_kind: String,
    pub labels: Vec<String>,
    pub values: Vec<f64>,
    /// The value as Godot writes it, for values without numbered fields.
    pub text: String,
    /// The arguments of a call, as they are typed, and their names.
    pub arguments: String,
    pub hint: String,
    /// Free, linear, balanced or mirrored handles, for a Bézier key.
    pub handle_mode: Option<i64>,
}

pub const HANDLE_MODES: [&str; 4] = ["Libre", "Linéaire", "Équilibrée", "Miroir"];

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PropertyChoice {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// A value track can animate it.
    #[serde(default)]
    pub value: bool,
    /// A Bézier curve can animate it: a number, or one component of a vector or colour.
    #[serde(default)]
    pub curve: bool,
}

/// Properties a value track, or a curve, can animate whose name contains every
/// word of the filter, in Godot's order.
pub fn filter_properties<'a>(properties: &'a [PropertyChoice], filter: &str, curve: bool) -> Vec<&'a PropertyChoice> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    properties
        .iter()
        .filter(|property| if curve { property.curve } else { property.value })
        .filter(|property| {
            let name = property.name.to_lowercase();
            words.iter().all(|word| name.contains(word.as_str()))
        })
        .collect()
}

#[derive(Default)]
pub struct Animation {
    pub players: Arc<Vec<Player>>,
    pub player: Option<String>,
    pub clip: Option<String>,
    pub time: f64,
    /// When playback started, and from which time.
    pub playing: Option<(Instant, f64)>,
    /// Godot shows a sampled pose instead of the scene's own.
    pub previewing: bool,
    ticket: u64,
    timeline: Bounds<Pixels>,
    scrubbing: bool,
    /// The track whose keys are selected or receive new keys.
    pub track: Option<usize>,
    /// Selected keys as (track, key) pairs, on one or more tracks.
    pub selected: Vec<(usize, usize)>,
    /// The key to keep alone if a click on the selection ends without a drag.
    narrow_to: Option<(usize, usize)>,
    /// Where a key drag started, and how far it went.
    key_drag: Option<(Pixels, Pixels)>,
    request: u64,
    pub pending_keys: Option<u64>,
    /// The playhead to pose again once Godot reloads an edited animation.
    pub resume: Option<f64>,
    pub verify_points: std::collections::HashMap<String, Point<Pixels>>,
    /// The single selected key, once Godot has described it.
    pub key: Option<KeyInfo>,
    pub pending_key: Option<u64>,
    /// The track and key times to select again after an edit reloads the scene.
    pub reselect: Option<Vec<(usize, f64)>>,
    /// The track to select after a track edit reloads the scene.
    pub retrack: Option<i64>,
    /// The row that offers new tracks for the node selected in the scene.
    pub add_menu: bool,
    /// The animatable properties Godot listed for one node, by node path.
    pub properties: Option<(String, Vec<PropertyChoice>)>,
    /// The new-track row adds Bézier curves instead of value tracks.
    pub curve: bool,
    pub pending_properties: Option<u64>,
    /// The methods the chosen track can call, once Godot listed them.
    pub methods: Option<Vec<MethodChoice>>,
    pub pending_methods: Option<u64>,
    /// The sounds of the project, when a key needs one.
    sounds: Vec<String>,
    /// The full name of the animation to open after an edit reloads the scene.
    pub pending_clip: Option<String>,
    /// Scrolls the track list to a track chosen by an edit.
    pub scroll: gpui::ScrollHandle,
    /// The timeline shows the Bézier curves instead of the track rows.
    pub curves: bool,
    /// How the curve view last mapped time and value to pixels.
    curve_view: Option<curves::CurveView>,
    /// A key or handle dragged in the curve view.
    curve_drag: Option<curves::CurveDrag>,
    /// A released drag, drawn until Godot reloads the edited curve.
    curve_release: Option<curves::CurveDrag>,
}

impl Animation {
    /// Selects a track and brings its row into view.
    pub fn show_track(&mut self, track: usize) {
        self.track = Some(track);
        self.scroll.scroll_to_item(track);
    }
}

impl Animation {
    /// Forgets the preview on this side. Godot restores the pose itself.
    fn clear_keys(&mut self) {
        self.selected.clear();
        self.key_drag = None;
        self.curve_drag = None;
        self.key = None;
        self.pending_key = None;
    }

    pub fn halt(&mut self) {
        self.playing = None;
        self.previewing = false;
        self.scrubbing = false;
        self.ticket += 1;
    }

    pub fn current(&self) -> Option<(&Player, &Clip)> {
        let player = self
            .players
            .iter()
            .find(|player| Some(&player.path) == self.player.as_ref())?;
        let clip = player
            .animations
            .iter()
            .find(|clip| Some(&clip.name) == self.clip.as_ref())?;
        Some((player, clip))
    }

    /// Keeps the chosen player and clip when they still exist.
    pub fn set_players(&mut self, players: Vec<Player>) {
        self.halt();
        self.curve_release = None;
        self.players = Arc::new(players);
        let player = self
            .player
            .clone()
            .filter(|path| self.players.iter().any(|player| &player.path == path))
            .or_else(|| self.players.first().map(|player| player.path.clone()));
        self.choose_player(player);
    }

    fn choose_player(&mut self, path: Option<String>) {
        let clip = if self.player == path { self.clip.clone() } else { None };
        self.player = path;
        let Some(player) = self
            .players
            .iter()
            .find(|player| Some(&player.path) == self.player.as_ref())
        else {
            self.clip = None;
            return;
        };
        let names = || player.animations.iter().map(|clip| &clip.name);
        let chosen = clip
            .clone()
            .filter(|name| names().any(|clip| clip == name))
            .or_else(|| names().find(|name| **name == player.autoplay).cloned())
            .or_else(|| names().find(|name| name.as_str() != "RESET").cloned())
            .or_else(|| names().next().cloned());
        self.clear_keys();
        if chosen != clip {
            self.time = 0.;
            self.track = None;
        }
        self.clip = chosen;
    }

    /// Opens an animation of the current player by its full name, if it exists.
    pub fn open_clip(&mut self, name: &str) {
        let exists = self.players.iter().any(|player| {
            Some(&player.path) == self.player.as_ref() && player.animations.iter().any(|clip| clip.name == name)
        });
        if exists && self.clip.as_deref() != Some(name) {
            self.choose_clip(name.to_owned());
        }
    }

    fn choose_clip(&mut self, name: String) {
        self.add_menu = false;
        self.clip = Some(name);
        self.time = 0.;
        self.track = None;
        self.clear_keys();
    }
}

impl Workbench {
    /// A player chosen in the scene tree opens in the panel.
    pub(super) fn follow_animation_player(&mut self, path: &str) {
        if self.animation.player.as_deref() != Some(path)
            && self.animation.players.iter().any(|player| player.path == path)
        {
            self.animation.halt();
            self.animation.choose_player(Some(path.into()));
        }
    }

    pub(super) fn animation_pose(&mut self, time: f64) {
        let Some((player, clip)) = self.animation.current() else {
            return;
        };
        let time = time.clamp(0., clip.length.max(0.));
        let command = format!(
            "animation_pose {}",
            serde_json::json!({
                "player": player.path,
                "animation": clip.name,
                "time": time,
                "playing": self.animation.playing.is_some(),
                "probe": self.modes.animation || self.modes.calls,
            })
        );
        self.animation.time = time;
        self.animation.previewing = true;
        self.send(&command);
    }

    pub(super) fn animation_play(&mut self, cx: &mut Context<Self>) {
        let Some((_, clip)) = self.animation.current() else {
            return;
        };
        if self.busy() {
            return;
        }
        if self.animation.time >= clip.length && !clip.looped {
            self.animation.time = 0.;
        }
        self.animation.ticket += 1;
        let ticket = self.animation.ticket;
        self.animation.playing = Some((Instant::now(), self.animation.time));
        self.animation_pose(self.animation.time);
        cx.spawn(async move |entity, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let playing = entity
                    .update(cx, |this, cx| this.animation_tick(ticket, cx))
                    .unwrap_or(false);
                if !playing {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn animation_tick(&mut self, ticket: u64, cx: &mut Context<Self>) -> bool {
        if self.animation.ticket != ticket {
            return false;
        }
        let (Some((start, from)), Some((_, clip))) =
            (self.animation.playing, self.animation.current())
        else {
            return false;
        };
        let (length, looped) = (clip.length, clip.looped);
        let mut time = from + start.elapsed().as_secs_f64();
        if time >= length {
            if looped && length > 0. {
                time %= length;
            } else {
                time = length;
                self.animation.playing = None;
            }
        }
        self.animation_pose(time);
        cx.notify();
        self.animation.playing.is_some()
    }

    pub(super) fn animation_pause(&mut self) {
        self.animation.playing = None;
        self.animation.ticket += 1;
    }

    /// Stops playback and gives the scene its own pose back.
    pub(super) fn animation_stop(&mut self) {
        let previewing = self.animation.previewing;
        self.animation.halt();
        self.animation.time = 0.;
        if previewing {
            self.send("animation_reset");
        }
    }

    fn scrub(&mut self, x: Pixels) {
        let Some(length) = self.animation.current().map(|(_, clip)| clip.length) else {
            return;
        };
        let bounds = self.animation.timeline;
        if bounds.size.width <= px(0.) {
            return;
        }
        let fraction = ((x - bounds.origin.x) / bounds.size.width).clamp(0., 1.) as f64;
        self.animation_pause();
        self.animation_pose(fraction * length);
    }

    /// Keys can change when the clip is saved in this scene and nothing else is pending.
    pub(super) fn keys_editable(&self) -> bool {
        self.animation
            .current()
            .and_then(|(_, clip)| clip.resource.as_deref())
            .is_some_and(|resource| self.document.animation_editable(resource))
    }

    /// Adds an empty AnimationPlayer at the root of the open scene.
    pub(super) fn add_animation_player(&mut self) {
        if self.busy() {
            self.status = "Une modification est déjà en cours.".into();
            return;
        }
        let result = self
            .document
            .create_node(crate::NodeKind::AnimationPlayer, [0.; 3], &self.selected_paths, &self.live_paths())
            .and_then(|mut change| {
                // The preview selects 3D nodes only: the selection stays and the
                // panel opens the new player once Godot reloads the scene.
                let name = change.after.pop().unwrap_or_default();
                change.after = change.before.clone();
                self.stage_edit(change)?;
                self.animation.player = Some(name);
                Ok(())
            });
        if let Err(error) = result {
            self.status = error;
        }
    }

    /// Godot edits a copy of the track and answers with the text to write.
    pub(super) fn edit_keys(&mut self, op: &str, delta: f64) {
        self.send_key_edit(op, serde_json::json!({ "delta": delta }));
    }

    fn send_key_edit(&mut self, op: &str, extra: serde_json::Value) -> bool {
        let (Some((player, clip)), Some(track)) = (self.animation.current(), self.animation.track)
        else {
            return false;
        };
        let (player, clip) = (player.path.clone(), clip.name.clone());
        if !self.keys_editable() || self.busy() || (op != "insert" && self.animation.selected.is_empty()) {
            return false;
        }
        self.animation.request += 1;
        let request = self.animation.request;
        let mut payload = serde_json::json!({
            "request": request,
            "player": player,
            "animation": clip,
            "track": track,
            "op": op,
            "keys": self.animation.selected,
            "time": self.animation.time,
        });
        if let (Some(payload), serde_json::Value::Object(extra)) = (payload.as_object_mut(), extra) {
            payload.extend(extra);
        }
        self.animation.resume = self.animation.previewing.then_some(self.animation.time);
        self.animation.pending_keys = Some(request);
        self.send(&format!("animation_keys {payload}"));
        true
    }

    /// Godot edits a copy of the animation and answers with its whole track block.
    pub(super) fn edit_tracks(&mut self, op: &str, extra: serde_json::Value) -> bool {
        let Some((player, clip)) = self.animation.current() else {
            return false;
        };
        let (player, clip) = (player.path.clone(), clip.name.clone());
        if !self.keys_editable() || self.busy() || (op != "add" && self.animation.track.is_none()) {
            return false;
        }
        self.animation.request += 1;
        let request = self.animation.request;
        let mut payload = serde_json::json!({
            "request": request,
            "player": player,
            "animation": clip,
            "track": self.animation.track,
            "op": op,
        });
        if let (Some(payload), serde_json::Value::Object(extra)) = (payload.as_object_mut(), extra) {
            payload.extend(extra);
        }
        self.animation.resume = self.animation.previewing.then_some(self.animation.time);
        self.animation.pending_keys = Some(request);
        self.send(&format!("animation_tracks {payload}"));
        true
    }

    /// Godot prepares a settings change, a rename, a new or duplicated animation, or
    /// a removal. The host then edits the scene's sections and library.
    pub(super) fn edit_clip(&mut self, op: &str, extra: serde_json::Value) -> bool {
        let Some(player) = self
            .animation
            .players
            .iter()
            .find(|player| Some(&player.path) == self.animation.player.as_ref())
        else {
            return false;
        };
        let library = player.new_clip_library().map(|library| library.name.clone());
        let player = player.path.clone();
        if self.busy() {
            return false;
        }
        self.animation.request += 1;
        let request = self.animation.request;
        let mut payload = serde_json::json!({
            "request": request,
            "player": player,
            "animation": self.animation.clip,
            "library": library,
            "op": op,
        });
        if let (Some(payload), serde_json::Value::Object(extra)) = (payload.as_object_mut(), extra) {
            payload.extend(extra);
        }
        self.animation.resume = self.animation.previewing.then_some(self.animation.time);
        self.animation.pending_keys = Some(request);
        self.send(&format!("animation_clip {payload}"));
        true
    }

    /// Opens the name field of the Animation strip with a suggested name.
    fn start_clip_name(&mut self, mode: ClipName, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(player) = self
            .animation
            .players
            .iter()
            .find(|player| Some(&player.path) == self.animation.player.as_ref())
        else {
            return;
        };
        let current = self.animation.current().map(|(_, clip)| clip);
        let text = match (mode, current) {
            (ClipName::Rename, Some(clip)) => clip.name.rsplit('/').next().unwrap_or(&clip.name).to_owned(),
            (ClipName::Duplicate, Some(clip)) => {
                let key = clip.name.rsplit('/').next().unwrap_or(&clip.name);
                player.free_name(&clip.library, &format!("{key}_copie"))
            }
            _ => {
                let library = player.new_clip_library().map_or("", |library| library.name.as_str());
                player.free_name(library, "nouvelle_animation")
            }
        };
        self.number_input = Some(NumberInput { target: InputTarget::ClipName(mode), text, select_all: true });
        self.status = "Entrée pour valider · Échap pour annuler".into();
        window.focus(&self.focus, cx);
    }

    /// Validates the name field of the Animation strip.
    pub(super) fn finish_clip_name(&mut self, mode: ClipName, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.contains(['"', '\\', '/', ':', ',', '[']) {
            return Err("Ce nom n’est pas valide. Les caractères / : , [ \" et \\ sont interdits.".into());
        }
        let (op, library) = match (mode, self.animation.current()) {
            (ClipName::Rename, Some((_, clip))) => {
                if clip.name.rsplit('/').next() == Some(name) {
                    return Ok(());
                }
                ("rename", clip.library.clone())
            }
            (ClipName::Duplicate, Some((_, clip))) => ("duplicate", clip.library.clone()),
            (ClipName::New, _) => {
                let player = self
                    .animation
                    .players
                    .iter()
                    .find(|player| Some(&player.path) == self.animation.player.as_ref())
                    .ok_or("Choisissez d’abord un lecteur.")?;
                // A player without libraries gets the default one with its first animation.
                let library = match player.new_clip_library() {
                    Some(library) => library.name.clone(),
                    None if player.libraries.is_empty() => String::new(),
                    None => return Err("Ce lecteur n’a pas de bibliothèque enregistrée dans la scène.".into()),
                };
                ("new", library)
            }
            _ => return Err("Choisissez d’abord une animation.".into()),
        };
        if self.edit_clip(op, serde_json::json!({ "name": name, "library": library })) {
            self.animation.pending_clip =
                Some(if library.is_empty() { name.to_owned() } else { format!("{library}/{name}") });
            Ok(())
        } else {
            Err("Une modification est déjà en cours.".into())
        }
    }

    /// The tracks the node selected in the scene can receive: label, type and property.
    /// Opens the property filter and asks Godot for the selected node's
    /// animatable properties unless it already listed them.
    fn start_property_filter(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let [path] = self.selected_paths.as_slice() else {
            return;
        };
        let path = path.clone();
        if self.animation.properties.as_ref().is_none_or(|(node, _)| *node != path) {
            self.animation.properties = None;
            self.animation.request += 1;
            let request = self.animation.request;
            self.animation.pending_properties = Some(request);
            self.send(&format!(
                "animation_properties {}",
                serde_json::json!({ "request": request, "node": path })
            ));
        }
        self.number_input = Some(NumberInput { target: InputTarget::TrackProperty, text: String::new(), select_all: false });
        self.status = "Tapez pour filtrer · Entrée ajoute la première propriété · Échap pour annuler".into();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Adds a value track for a property listed by Godot, or for the first
    /// property that matches the filter.
    pub(super) fn add_property_track(&mut self, filter: &str) -> Result<(), String> {
        let (node, properties) = self.animation.properties.as_ref().ok_or("Godot n’a pas encore listé les propriétés.")?;
        let curve = self.animation.curve;
        let matches = filter_properties(properties, filter, curve);
        let property = matches
            .iter()
            .find(|property| property.name == filter.trim())
            .or_else(|| matches.first())
            .ok_or("Aucune propriété ne correspond.")?
            .name
            .clone();
        let node = node.clone();
        let kind = if curve { "bezier" } else { "value" };
        if self.edit_tracks("add", serde_json::json!({ "type": kind, "property": property, "node": node })) {
            self.animation.add_menu = false;
            Ok(())
        } else {
            Err("Une modification est déjà en cours.".into())
        }
    }

    fn track_choices(&self) -> Option<(String, Vec<TrackChoice>)> {
        let [path] = self.selected_paths.as_slice() else {
            return None;
        };
        let node = self.nodes.iter().find(|node| &node.path == path)?;
        let mut choices = Vec::new();
        if node.spatial {
            choices.extend([
                ("Position", "position", ""),
                ("Rotation", "rotation", ""),
                ("Échelle", "scale", ""),
                ("Visibilité", "value", "visible"),
            ]);
        }
        if node.class.starts_with("AudioStreamPlayer") {
            choices.push(("Son", "audio", ""));
        }
        choices.push(("Méthode", "method", ""));
        match node.optics {
            Some(crate::optics::Optics::Light { .. }) => {
                choices.extend([("Énergie", "value", "light_energy"), ("Couleur", "value", "light_color")])
            }
            Some(crate::optics::Optics::Camera { .. }) => choices.push(("Champ de vision", "value", "fov")),
            None => {}
        }
        Some((node.name.clone(), choices))
    }

    /// Sets the time (field -1) or one value field of the single selected key.
    pub(super) fn set_key_field(&mut self, field: i64, number: f64) -> Result<(), String> {
        let info = self.animation.key.clone().ok_or("Choisissez une seule clé.")?;
        if !self.keys_editable() {
            return Err("Les clés de cette animation sont en lecture seule.".into());
        }
        let current = if field < 0 {
            info.time
        } else {
            *info.values.get(field as usize).ok_or("Ce champ n’existe pas.")?
        };
        if current == number {
            return Ok(());
        }
        if self.send_key_edit("set", serde_json::json!({ "field": field, "number": number })) {
            Ok(())
        } else {
            Err("Une modification est déjà en cours.".into())
        }
    }

    /// Asks Godot for the value of the selected key when exactly one is selected.
    pub(super) fn request_key(&mut self) {
        self.animation.key = None;
        self.animation.pending_key = None;
        let (Some((player, clip)), &[(track, key)]) = (self.animation.current(), self.animation.selected.as_slice())
        else {
            return;
        };
        let (player, clip) = (player.path.clone(), clip.name.clone());
        self.animation.request += 1;
        let request = self.animation.request;
        let command = format!(
            "animation_key {}",
            serde_json::json!({
                "request": request,
                "player": player,
                "animation": clip,
                "track": track,
                "key": key,
            })
        );
        self.animation.pending_key = Some(request);
        self.send(&command);
    }

    /// Selects the keys an edit moved, inserted or changed, as Godot did.
    pub(super) fn reselect_keys(&mut self) {
        let Some(wanted) = self.animation.reselect.take() else {
            return;
        };
        let Some((_, clip)) = self.animation.current() else {
            return;
        };
        let mut selected = Vec::new();
        for (track, time) in &wanted {
            if let Some(found) = clip
                .tracks
                .get(*track)
                .and_then(|row| row.keys.iter().position(|key| (key - time).abs() < 1e-4))
                && !selected.contains(&(*track, found))
            {
                selected.push((*track, found));
            }
        }
        if let Some(&(track, _)) = selected.last() {
            self.animation.show_track(track);
            self.animation.selected = selected;
            self.request_key();
        }
    }

    pub(super) fn delete_keys(&mut self) -> bool {
        if self.animation.selected.is_empty() || !self.keys_editable() {
            return false;
        }
        self.edit_keys("delete", 0.);
        true
    }

    /// A plain click selects one key. Shift adds or removes a key on any track.
    fn select_key(&mut self, track: usize, key: usize, toggle: bool, x: Pixels) {
        // A click on a key of the selection keeps it, so the group can be dragged.
        self.animation.narrow_to = None;
        if !toggle {
            if self.animation.selected.contains(&(track, key)) && self.animation.selected.len() > 1 {
                self.animation.narrow_to = Some((track, key));
            } else {
                self.animation.selected.retain(|selected| *selected == (track, key));
            }
        }
        self.animation.track = Some(track);
        match self.animation.selected.iter().position(|selected| *selected == (track, key)) {
            Some(index) if toggle => {
                self.animation.selected.remove(index);
            }
            Some(_) => {}
            None => self.animation.selected.push((track, key)),
        }
        self.animation.key_drag = self
            .keys_editable()
            .then_some((x, px(0.)))
            .filter(|_| self.animation.selected.contains(&(track, key)));
        self.request_key();
    }

    fn finish_key_drag(&mut self) {
        let narrow_to = self.animation.narrow_to.take();
        let drag = self.animation.key_drag.take();
        let offset = drag.map_or(px(0.), |(_, offset)| offset);
        if let Some(key) = narrow_to.filter(|_| offset.abs() <= px(3.)) {
            self.animation.selected = vec![key];
            self.request_key();
            return;
        }
        if drag.is_none() {
            return;
        }
        let (Some((_, clip)), width) = (self.animation.current(), self.animation.timeline.size.width)
        else {
            return;
        };
        if offset.abs() > px(3.) && width > px(0.) {
            let delta = (offset / width) as f64 * clip.length;
            self.edit_keys("move", delta);
        }
    }

    pub(super) fn animation_button(&self, cx: &mut Context<Self>) -> Div {
        let active = self.panel_shown(Panel::Animation);
        theme::control(
            if self.animation.previewing {
                "Animation · aperçu"
            } else {
                "Animation"
            },
            active,
        )
        .flex_none()
        .h(theme::tall(23.))
        .text_size(theme::text(11.))
        .relative()
        .children(self.point_of("status:Animation".into(), cx))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                if active {
                    this.update_layout(cx, |layout| layout.toggle(Panel::Animation));
                } else {
                    this.reveal_panel(Panel::Animation, cx);
                }
            }),
        )
    }

    fn verify_point(&self, name: String, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        (self.modes.session || self.modes.animation || self.modes.keys || self.modes.values || self.modes.tracks || self.modes.clips || self.modes.player || self.modes.bezier || self.modes.curves || self.modes.sliders || self.modes.calls).then(|| {
            let entity = cx.entity();
            crate::workspaces::hit_box(move |hitbox, cx| {
                entity.update(cx, |this, _| {
                    let point = this.test.mark(name.clone(), hitbox);
                    this.animation.verify_points.insert(name.clone(), point);
                });
            })
        })
    }

    pub(super) fn animation_panel(&self, cx: &mut Context<Self>) -> Div {
        let current = self.animation.current();
        let detail = match current {
            Some(_) if self.keys_editable() => "Clés modifiables · l’aperçu ne modifie pas la scène",
            Some((_, clip)) if clip.resource.is_none() => "Animation d’un autre fichier · aperçu seul",
            Some(_) => "Aperçu seul",
            None => "",
        };
        let panel = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::get().field))
            .child(self.pane_header(Panel::Animation, detail, None, cx));
        if self.animation.players.is_empty() {
            return panel.child(
                div()
                    .px_3()
                    .py_2()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .text_size(theme::text(12.))
                    .text_color(rgb(theme::get().muted))
                    .child("Aucun AnimationPlayer dans cette scène.")
                    .child(self.add_player_button(cx)),
            );
        }
        panel
            .child(self.animation_toolbar(cx))
            .children(if self.animation.add_menu {
                Some(self.add_track_strip(cx))
            } else {
                self.key_strip(cx).or_else(|| self.track_strip(cx)).or_else(|| self.clip_strip(cx))
            })
            .children(self.animation.add_menu.then(|| self.property_strip(cx)).flatten())
            .children(self.call_strip(cx))
            .child(match current {
                Some((_, clip)) => self.animation_timeline(clip, cx),
                None => div()
                    .px_3()
                    .py_2()
                    .text_size(theme::text(12.))
                    .text_color(rgb(theme::get().muted))
                    .child("Ce lecteur n’a aucune animation."),
            })
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.move_curve_drag(event) {
                    cx.notify();
                    return;
                }
                if let Some((start, offset)) = &mut this.animation.key_drag {
                    if event.pressed_button == Some(MouseButton::Left) {
                        *offset = event.position.x - *start;
                    } else {
                        this.animation.key_drag = None;
                    }
                    cx.notify();
                    return;
                }
                if this.animation.scrubbing {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.scrub(event.position.x);
                        cx.notify();
                    } else {
                        this.animation.scrubbing = false;
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.animation.scrubbing = false;
                    this.finish_key_drag();
                    this.finish_curve_drag();
                    cx.notify();
                }),
            )
    }

    /// The open animation's name, length, loop and step, and the actions on it.
    fn clip_strip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let player = self
            .animation
            .players
            .iter()
            .find(|player| Some(&player.path) == self.animation.player.as_ref())?;
        let clip = self.animation.current().map(|(_, clip)| clip);
        let saved = clip.is_some_and(|clip| clip.library_resource.is_some()) && self.keys_editable();
        let can_add = player.new_clip_library().is_some() || player.libraries.is_empty();
        let input = self.number_input.as_ref().filter(|input| matches!(input.target, InputTarget::ClipName(_)));
        let mut strip = wrapping_strip();
        if let Some(input) = input {
            let label = match input.target {
                InputTarget::ClipName(ClipName::New) => "Nouvelle animation",
                InputTarget::ClipName(ClipName::Duplicate) => "Copie",
                _ => "Nouveau nom",
            };
            return Some(
                strip
                    .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).child(label))
                    .child(
                        div()
                            .w(px(220.))
                            .h(theme::tall(22.))
                            .px_2()
                            .flex()
                            .items_center()
                            .rounded(crate::theme::small())
                            .border_1()
                            .border_color(rgb(theme::get().accent))
                            .bg(rgb(if input.select_all { theme::get().selected } else { theme::get().field }))
                            .child(if input.select_all { input.text.clone() } else { format!("{}▏", input.text) }),
                    )
                    .child(div().text_color(rgb(theme::get().muted)).child("Entrée pour valider · Échap pour annuler")),
            );
        }
        let action = |label: &'static str, enabled: bool, name: &'static str, cx: &mut Context<Self>| {
            theme::action(label, enabled).relative().flex_none().children(self.verify_point(name.into(), cx))
        };
        strip = strip.child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).child("Animation"));
        if let Some(clip) = clip {
            strip = strip.child(div().flex_none().max_w(px(140.)).truncate().text_color(rgb(theme::get().muted)).child(clip.name.clone()));
        }
        // Actions come first so they stay visible in a narrow panel.
        strip = strip.child(theme::separator()).child(action("+ Nouvelle", can_add, "clip-add", cx).when(can_add, |button| {
            button.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.start_clip_name(ClipName::New, window, cx);
                    cx.notify();
                }),
            )
        }));
        let Some(clip) = clip else {
            return Some(strip);
        };
        strip = strip
            .child(action("Renommer", saved, "clip-rename", cx).when(saved, |button| {
                button.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.start_clip_name(ClipName::Rename, window, cx);
                        cx.notify();
                    }),
                )
            }))
            .child(action("Dupliquer", saved, "clip-duplicate", cx).when(saved, |button| {
                button.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.start_clip_name(ClipName::Duplicate, window, cx);
                        cx.notify();
                    }),
                )
            }))
            .child(action("Supprimer l’animation", saved, "clip-delete", cx).when(saved, |button| {
                button.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.animation_stop();
                        this.edit_clip("delete", serde_json::json!({}));
                        cx.notify();
                    }),
                )
            }))
            .child(theme::separator())
            .child(self.clip_field(ClipSetting::Length, "Durée", clip.length, saved, cx));
        let mut loops = theme::tool_group();
        for (mode, label) in LOOP_MODES.iter().enumerate() {
            let active = clip.loop_mode as usize == mode;
            loops = loops.child(
                theme::control(*label, active)
                    .relative()
                    .h(theme::tall(22.))
                    .flex_none()
                    .children(self.verify_point(format!("clip-loop:{mode}"), cx))
                    .when(saved && !active, |control| {
                        control.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.edit_clip("settings", serde_json::json!({ "field": "loop_mode", "value": mode }));
                                cx.notify();
                            }),
                        )
                    }),
            );
        }
        strip = strip.child(loops).child(self.clip_field(ClipSetting::Step, "Pas", clip.step, saved, cx));
        if !saved {
            strip = strip.child(div().flex_none().text_color(rgb(theme::get().disabled)).child("Lecture seule"));
        }
        Some(strip)
    }

    fn clip_field(&self, setting: ClipSetting, label: &str, value: f64, editable: bool, cx: &mut Context<Self>) -> Div {
        let target = InputTarget::ClipSetting(setting);
        let input = self.number_input.as_ref().filter(|input| input.target == target);
        let caption = match input {
            Some(input) if input.select_all => input.text.clone(),
            Some(input) => format!("{}▏", input.text),
            None => format!("{} s", decimals(value)),
        };
        let name = match setting {
            ClipSetting::Length => "clip-length",
            ClipSetting::Step => "clip-step",
        };
        div()
            .relative()
            .w(px(100.))
            .flex_none()
            .h(theme::tall(22.))
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(if input.is_some() { theme::get().accent } else { theme::get().border }))
            .bg(rgb(if input.is_some_and(|input| input.select_all) { theme::get().selected } else { theme::get().field }))
            .text_color(rgb(if editable { theme::get().text } else { theme::get().muted }))
            .when(editable, |field| field.hover(|style| style.bg(rgb(theme::get().control))).cursor_pointer())
            .children(self.verify_point(name.into(), cx))
            .child(div().flex_none().text_color(rgb(theme::get().muted)).child(label.to_owned()))
            .child(div().flex_1().min_w_0().text_right().truncate().child(caption))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if editable {
                        this.number_input = Some(NumberInput { target, text: value.to_string(), select_all: true });
                        this.status = "Entrée pour valider · Échap pour annuler".into();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                }),
            )
    }

    /// New tracks for the node selected in the scene tree.
    fn add_track_strip(&self, cx: &mut Context<Self>) -> Div {
        let strip = wrapping_strip();
        let Some((name, choices)) = self.track_choices() else {
            return strip.child(
                div()
                    .text_color(rgb(theme::get().muted))
                    .child("Sélectionnez un seul nœud dans l’arbre pour lui ajouter une piste."),
            );
        };
        let curve = self.animation.curve;
        strip
            .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).child("Nouvelle piste"))
            .child(div().flex_none().max_w(px(180.)).truncate().text_color(rgb(theme::get().muted)).child(name))
            .child(theme::separator())
            .child(
                theme::control("Courbe de Bézier", curve)
                    .id("curve-mode")
                    .relative()
                    .h(theme::tall(22.))
                    .flex_none()
                    .tooltip(|_, cx| theme::tooltip(cx, "Animer un nombre avec des poignées de Bézier"))
                    .children(self.verify_point("curve-mode".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.animation.curve = !this.animation.curve;
                            cx.notify();
                        }),
                    ),
            )
            .children((!curve).then(theme::separator))
            .children(choices.into_iter().filter(|_| !curve).map(|(label, kind, property)| {
                theme::action(label, true)
                    .relative()
                    .flex_none()
                    .children(self.verify_point(format!("track-kind:{label}"), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let node = this.selected_paths.first().cloned().unwrap_or_default();
                            if this.edit_tracks(
                                "add",
                                serde_json::json!({ "type": kind, "property": property, "node": node }),
                            ) {
                                this.animation.add_menu = false;
                            }
                            cx.notify();
                        }),
                    )
            }))
            .child(theme::separator())
            .child(self.property_filter_field(cx))
            .child(
                theme::action("Fermer", true).ml_auto().flex_none().relative().children(self.point_of("track-add:close".into(), cx)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.animation.add_menu = false;
                        if this.number_input.as_ref().is_some_and(|input| input.target == InputTarget::TrackProperty) {
                            this.number_input = None;
                        }
                        cx.notify();
                    }),
                ),
            )
    }

    fn property_filter_field(&self, cx: &mut Context<Self>) -> Div {
        let input = self.number_input.as_ref().filter(|input| input.target == InputTarget::TrackProperty);
        let caption = match input {
            Some(input) => format!("{}▏", input.text),
            None if self.animation.curve => "Propriété ou composante…".into(),
            None => "Autre propriété…".into(),
        };
        div()
            .relative()
            .w(px(180.))
            .flex_none()
            .h(theme::tall(22.))
            .flex()
            .items_center()
            .px_2()
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(if input.is_some() { theme::get().accent } else { theme::get().border }))
            .bg(rgb(theme::get().field))
            .text_color(rgb(if input.is_some() { theme::get().text } else { theme::get().muted }))
            .hover(|style| style.bg(rgb(theme::get().control)))
            .cursor_pointer()
            .children(self.verify_point("property-filter".into(), cx))
            .child(div().min_w_0().truncate().child(caption))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.start_property_filter(window, cx)),
            )
    }

    /// The properties matching the filter, as a row under the new-track strip.
    fn property_strip(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        let input = self.number_input.as_ref().filter(|input| input.target == InputTarget::TrackProperty)?;
        let row = strip_row().id("animation-properties").overflow_x_scroll();
        let Some((_, properties)) = &self.animation.properties else {
            return Some(row.child(div().text_color(rgb(theme::get().muted)).child("Lecture des propriétés…")));
        };
        let matches = filter_properties(properties, &input.text, self.animation.curve);
        if matches.is_empty() {
            return Some(row.child(div().text_color(rgb(theme::get().muted)).child("Aucune propriété ne correspond.")));
        }
        Some(row.children(matches.into_iter().map(|property| {
            let name = property.name.clone();
            theme::action(property.name.clone(), true)
                .id(format!("property-{name}"))
                .relative()
                .flex_none()
                .children(self.verify_point(format!("property:{name}"), cx))
                .tooltip({
                    let kind = property.kind.clone();
                    move |_, cx| theme::tooltip(cx, kind.clone())
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.number_input = None;
                        this.status.clear();
                        if let Err(error) = this.add_property_track(&name) {
                            this.status = error;
                        }
                        cx.notify();
                    }),
                )
        })))
    }

    /// The selected track's settings, order and removal.
    fn track_strip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (_, clip) = self.animation.current()?;
        let index = self.animation.track?;
        let track = clip.tracks.get(index)?;
        let editable = self.keys_editable();
        let count = clip.tracks.len();
        // Godot's icons and words for moving and removing a track.
        let button = |icon: &'static str, tip: &'static str, enabled: bool, name: String, op: &'static str, extra: serde_json::Value, cx: &mut Context<Self>| {
            theme::icon_action(icon, enabled && editable)
                .size(theme::tall(22.))
                .id(gpui::SharedString::from(name.clone()))
                .tooltip(theme::hint(tip))
                .relative()
                .flex_none()
                .children(self.verify_point(name, cx))
                .when(enabled && editable, |button| {
                    button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.edit_tracks(op, extra.clone());
                            cx.notify();
                        }),
                    )
                })
        };
        let toggle = |label: &'static str, on: bool, name: String, op: &'static str, cx: &mut Context<Self>| {
            theme::control(label, on)
                .relative()
                .h(theme::tall(22.))
                .flex_none()
                .children(self.verify_point(name, cx))
                .when(editable, |toggle| {
                    toggle.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.edit_tracks(op, serde_json::json!({ "value": !on }));
                            cx.notify();
                        }),
                    )
                })
        };
        let mut strip = wrapping_strip()
            .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).child(format!("Piste {}", index + 1)))
            .child(div().flex_none().text_color(rgb(theme::get().disabled)).child(track.kind_label()))
            .child(div().min_w_0().max_w(px(200.)).truncate().text_color(rgb(theme::get().muted)).child(track.path.clone()))
            .child(theme::separator());
        if track.kind == "audio" {
            strip = strip.child(toggle("Mélange", track.blend, "track-blend".into(), "use_blend", cx));
        }
        if track.interpolated() {
            let modes = if matches!(track.kind.as_str(), "value" | "rotation") { 5 } else { 3 };
            let mut group = theme::tool_group();
            for (mode, label) in INTERPOLATIONS.iter().enumerate().take(modes.max(track.interp as usize + 1)) {
                let active = track.interp as usize == mode;
                group = group.child(
                    theme::control(*label, active)
                        .relative()
                        .h(theme::tall(22.))
                        .flex_none()
                        .children(self.verify_point(format!("interp:{mode}"), cx))
                        .when(editable && !active, |control| {
                            control.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.edit_tracks("interp", serde_json::json!({ "value": mode }));
                                    cx.notify();
                                }),
                            )
                        }),
                );
            }
            strip = strip
                .child(group)
                .child(toggle("↻ Boucle", track.loop_wrap, "track-loop".into(), "loop_wrap", cx));
        }
        strip = strip
            .child(toggle("Activée", track.enabled, "track-enabled".into(), "enabled", cx))
            .child(theme::separator())
            .child(button(crate::icons::PREVIOUS, "Déplacer vers le haut", index > 0, "track-up".into(), "move", serde_json::json!({ "direction": -1 }), cx))
            .child(button(crate::icons::NEXT, "Déplacer vers le bas", index + 1 < count, "track-down".into(), "move", serde_json::json!({ "direction": 1 }), cx))
            .child(
                button(crate::icons::REMOVE, "Supprimer la piste", true, "track-remove".into(), "remove", serde_json::json!({}), cx)
                    .ml_auto(),
            );
        Some(strip)
    }

    /// The time and value of the single selected key, edited field by field.
    fn key_strip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let info = self.animation.key.as_ref()?;
        if self.animation.selected != [(info.track, info.key)] {
            return None;
        }
        let editable = self.keys_editable();
        let unit = match info.value_kind.as_str() {
            "degrees" => "°",
            "audio" => " s",
            _ => "",
        };
        let mut strip = wrapping_strip()
            .child(
                div()
                    .flex_none()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(format!("Clé {}", info.key + 1)),
            )
            .child(self.key_field(InputTarget::KeyTime, "Temps", info.time, "s", editable, cx))
            .child(theme::separator());
        match info.value_kind.as_str() {
            "number" | "degrees" | "bezier" | "method" | "audio" => {
                strip = strip.children(matches!(info.value_kind.as_str(), "method" | "audio").then(|| self.call_fields(info, editable, cx)).into_iter().flatten());
                for (field, label) in info.labels.iter().enumerate() {
                    strip = strip.child(self.key_field(
                        InputTarget::KeyField(field),
                        label,
                        info.values[field],
                        unit,
                        editable,
                        cx,
                    ));
                }
            }
            "bool" => {
                let on = info.values.first().is_some_and(|value| *value != 0.);
                strip = strip.child(div().text_color(rgb(theme::get().muted)).child("Valeur")).child(
                    theme::control(if on { "Vrai" } else { "Faux" }, on)
                        .relative()
                        .h(theme::tall(22.))
                        .children(self.verify_point("keyfield:0".into(), cx))
                        .when(editable, |toggle| {
                            toggle.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(error) = this.set_key_field(0, if on { 0. } else { 1. }) {
                                        this.status = error;
                                    }
                                    cx.notify();
                                }),
                            )
                        }),
                );
            }
            _ => {
                strip = strip.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family("Menlo")
                        .text_color(rgb(theme::get().muted))
                        .child(info.text.clone()),
                );
            }
        }
        if let Some(current) = info.handle_mode {
            let modes = theme::tool_group().children(HANDLE_MODES.iter().enumerate().map(|(mode, label)| {
                let mode = mode as i64;
                theme::control(*label, current == mode)
                    .relative()
                    .h(theme::tall(22.))
                    .flex_none()
                    .children(self.verify_point(format!("handle-mode:{mode}"), cx))
                    .when(editable && current != mode, |button| {
                        button.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if !this.send_key_edit("handle_mode", serde_json::json!({ "value": mode })) {
                                    this.status = "Une modification est déjà en cours.".into();
                                }
                                cx.notify();
                            }),
                        )
                    })
            }));
            strip = strip.child(theme::separator()).child(modes);
        }
        Some(strip.when(!editable, |strip| {
            strip.child(div().ml_auto().flex_none().text_color(rgb(theme::get().disabled)).child("Lecture seule"))
        }))
    }

    fn key_field(
        &self,
        target: InputTarget,
        label: &str,
        value: f64,
        unit: &'static str,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let input = self.number_input.as_ref().filter(|input| input.target == target);
        let caption = match input {
            Some(input) if input.select_all => input.text.clone(),
            Some(input) => format!("{}▏", input.text),
            None if target == InputTarget::KeyTime => format!("{} s", decimals(value)),
            None => format!("{}{unit}", decimals(value)),
        };
        let tint = match label {
            "X" | "R" => theme::get().axes[0],
            "Y" | "G" => theme::get().axes[1],
            "Z" | "B" => theme::get().axes[2],
            _ => theme::get().muted,
        };
        let name = match target {
            InputTarget::KeyField(field) => format!("keyfield:{field}"),
            _ => "keyfield:time".into(),
        };
        div()
            .relative()
            .w(px(if label.len() > 8 { 156. } else if target == InputTarget::KeyTime { 116. } else { 96. }))
            .flex_none()
            .h(theme::tall(22.))
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(if input.is_some() { theme::get().accent } else { theme::get().border }))
            .bg(rgb(if input.is_some_and(|input| input.select_all) {
                theme::get().selected
            } else {
                theme::get().field
            }))
            .text_color(rgb(if editable { theme::get().text } else { theme::get().muted }))
            .when(editable, |field| field.hover(|style| style.bg(rgb(theme::get().control))).cursor_pointer())
            .children(self.verify_point(name, cx))
            .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).text_color(rgb(tint)).child(label.to_owned()))
            .child(div().flex_1().min_w_0().text_right().truncate().child(caption))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if editable {
                        this.number_input = Some(NumberInput {
                            target,
                            text: value.to_string(),
                            select_all: true,
                        });
                        this.status = "Entrée pour valider · Échap pour annuler".into();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                }),
            )
    }

    fn add_player_button(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        theme::action("+ AnimationPlayer", true)
            .id("add-player")
            .relative()
            .flex_none()
            .tooltip(|_, cx| theme::tooltip(cx, "Ajouter un AnimationPlayer à la racine de la scène"))
            .children(self.verify_point("player-add".into(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.add_animation_player();
                    cx.notify();
                }),
            )
    }

    fn animation_toolbar(&self, cx: &mut Context<Self>) -> Div {
        let animation = &self.animation;
        let current = animation.current();
        let players = theme::tool_group().children(animation.players.iter().map(|player| {
            let path = player.path.clone();
            let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
            theme::control(
                if path == "." { "Racine".to_owned() } else { name },
                animation.player.as_ref() == Some(&path),
            )
            .h(theme::tall(24.))
            .text_size(theme::text(12.))
            .relative()
            .children(self.point_of(format!("player:{}", player.path), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if this.animation.player.as_ref() != Some(&path) {
                        this.animation_stop();
                        this.animation.choose_player(Some(path.clone()));
                    }
                    cx.notify();
                }),
            )
        }));
        let player_clips = animation
            .players
            .iter()
            .find(|player| Some(&player.path) == animation.player.as_ref())
            .map(|player| player.animations.as_slice())
            .unwrap_or_default();
        // Animations get a row of their own that scrolls sideways, like tabs.
        let clips = div()
            .id("animation-clips")
            .h(theme::tall(30.))
            .flex_none()
            .w_full()
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .overflow_x_scroll()
            .border_b_1()
            .border_color(rgb(theme::get().border))
            .children(player_clips.iter().map(|clip| {
                    let name = clip.name.clone();
                    let active = animation.clip.as_ref() == Some(&name);
                    let point = self.verify_point(format!("clip:{name}"), cx);
                    theme::control(name.clone(), active)
                        .relative()
                        .h(theme::tall(24.))
                        .flex_none()
                        .text_size(theme::text(12.))
                        .when(name == "RESET" && !active, |chip| chip.text_color(rgb(theme::get().muted)))
                        .children(point)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if this.animation.clip.as_ref() != Some(&name) {
                                    this.animation_stop();
                                    this.animation.choose_clip(name.clone());
                                }
                                cx.notify();
                            }),
                        )
                }).collect::<Vec<_>>());
        let length = current.map_or(0., |(_, clip)| clip.length);
        let playing = animation.playing.is_some();
        let editable = self.keys_editable();
        let has_track = animation.track.is_some();
        let has_keys = !animation.selected.is_empty();
        let editing = if current.is_none() {
            theme::tool_group()
        } else if editable {
            theme::tool_group()
                .child(
                    theme::icon_control(crate::icons::ADD, animation.add_menu)
                        .id("add-track")
                        .tooltip(theme::hint("Ajouter une piste"))
                        .relative()
                        .children(self.verify_point("add-track".into(), cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.animation.add_menu = !this.animation.add_menu;
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    theme::icon_action(crate::icons::KEY, has_track)
                        .id("insert-key")
                        .tooltip(theme::hint("Insérer clé"))
                        .relative()
                        .children(self.verify_point("insert".into(), cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.insert_key(window, cx);
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    theme::icon_action(crate::icons::REMOVE, has_keys)
                        .id("delete-keys")
                        .tooltip(theme::hint("Supprimer clé(s)"))
                        .relative()
                        .children(self.verify_point("delete".into(), cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.delete_keys();
                                cx.notify();
                            }),
                        ),
                )
                .child(theme::separator())
        } else {
            theme::tool_group().child(
                div()
                    .px_2()
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().disabled))
                    .child("Clés en lecture seule"),
            )
        };
        let curves = theme::tool_group().children(current.map(|_| {
            theme::icon_control(crate::icons::BEZIER, animation.curves)
                .id("curve-view")
                .relative()
                .tooltip(theme::hint("Basculer entre l’éditeur de courbe de Bézier et l’éditeur de pistes."))
                .children(self.verify_point("curves".into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.animation.curves = !this.animation.curves;
                        this.animation.curve_drag = None;
                        this.animation.curve_view = None;
                        cx.notify();
                    }),
                )
        }));
        let transport = theme::tool_group()
            .child(
                theme::icon_action(crate::icons::PLAY_START, current.is_some())
                    .id("animation-start")
                    .tooltip(theme::hint("Revenir au début de l’animation"))
                    .relative()
                    .children(self.verify_point("start".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.animation_pause();
                            this.animation_pose(0.);
                            cx.notify();
                        }),
                    ),
            )
            .child(
                theme::icon_control(if playing { crate::icons::PAUSE } else { crate::icons::PLAY }, playing)
                    .id("animation-play")
                    .tooltip(theme::hint(if playing { "Mettre en pause/Arrêter l’animation" } else { "Lire l’animation" }))
                    .relative()
                    .children(self.verify_point("play".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if playing {
                                this.animation_pause();
                            } else {
                                this.animation_play(cx);
                            }
                            cx.notify();
                        }),
                    ),
            )
            .child(
                theme::icon_action(crate::icons::STOP, animation.previewing)
                    .id("animation-stop")
                    .tooltip(theme::hint("Arrêter l’aperçu et rendre les valeurs d’origine"))
                    .relative()
                    .children(self.verify_point("stop".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.animation_stop();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .w(px(112.))
                    .flex_none()
                    .text_right()
                    .font_family("Menlo")
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().muted))
                    .child(format!("{} / {} s", seconds(animation.time), seconds(length))),
            )
            .children(
                current
                    .filter(|(_, clip)| clip.looped)
                    .map(|_| div().text_size(theme::text(11.)).text_color(rgb(theme::get().muted)).child("↻ Boucle")),
            );
        let toolbar = div()
            .h(px(36.))
            .flex_none()
            .w_full()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(rgb(theme::get().border))
            .child(players)
            .child(div().flex_1())
            .child(curves)
            .child(editing)
            .child(transport);
        div().flex_none().w_full().flex().flex_col().child(toolbar).child(clips)
    }

    fn animation_timeline(&self, clip: &Clip, cx: &mut Context<Self>) -> Div {
        let length = clip.length.max(1e-6);
        let head = (self.animation.time / length).clamp(0., 1.) as f32;
        let playhead = move || {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(head))
                .w(px(1.))
                .bg(rgb(theme::get().accent))
        };
        let scrub_area = |area: Div, name: String, cx: &mut Context<Self>| {
            area.children(self.point_of(name, cx)).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.animation.scrubbing = true;
                    this.scrub(event.position.x);
                    cx.notify();
                }),
            )
        };
        let step = tick_step(clip.length);
        let ticks = (0..)
            .map(|index| index as f64 * step)
            .take_while(|time| *time <= clip.length + 1e-9)
            .take(60)
            .map(|time| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative((time / length) as f32))
                    .border_l_1()
                    .border_color(rgb(theme::get().border))
                    .pl(px(3.))
                    .text_size(theme::text(10.))
                    .text_color(rgb(theme::get().disabled))
                    .child(seconds(time))
            });
        let entity = cx.entity();
        let ruler = div()
            .relative()
            .flex_1()
            .h_full()
            .children(ticks)
            .child(playhead())
            .child(
                gpui::canvas(
                    move |bounds, _, cx| entity.update(cx, |this, _| this.animation.timeline = bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        let editable = self.keys_editable();
        let drag = self.animation.key_drag.map_or(px(0.), |(_, offset)| offset);
        let rows = clip.tracks.iter().enumerate().map(|(track_index, track)| {
            let muted = !track.previewed;
            let active = self.animation.track == Some(track_index);
            let keys = track.keys.iter().take(DRAWN_KEYS).enumerate().map(|(key, time)| {
                let selected = self.animation.selected.contains(&(track_index, key));
                let point = (track_index < 4 && key < 8)
                    .then(|| self.verify_point(format!("key:{track_index}:{key}"), cx))
                    .flatten();
                div()
                    .absolute()
                    .top(px(theme::scaled(ROW) / 2. - 5.))
                    .left(relative((time / length) as f32))
                    .ml(px(-5.) + if selected { drag } else { px(0.) })
                    .size(px(10.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .children(point)
                    .child(
                        div()
                            .size(px(if selected { 9. } else { 7. }))
                            .rounded(crate::theme::small())
                            .border_1()
                            .border_color(rgb(if selected { theme::get().text } else { theme::get().field }))
                            .bg(rgb(if selected {
                                theme::get().accent
                            } else if muted {
                                theme::get().disabled
                            } else {
                                theme::get().warning
                            })),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.select_key(track_index, key, event.modifiers.shift, event.position.x);
                            cx.notify();
                        }),
                    )
            }).collect::<Vec<_>>();
            let marks = self.call_marks(track, track_index, length, cx);
            let name_point = self.verify_point(format!("track:{track_index}"), cx);
            div()
                .h(theme::tall(ROW))
                .w_full()
                .flex_none()
                .flex()
                .border_b_1()
                .border_color(rgb(theme::get().divider))
                .when(active, |row| row.bg(rgb(theme::get().panel)))
                .child(
                    div()
                        .relative()
                        .w(px(NAME_COLUMN))
                        .h_full()
                        .flex_none()
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(theme::text(11.))
                        .cursor_pointer()
                        .when(active, |name| name.border_l_2().border_color(rgb(theme::get().accent)))
                        .children(name_point)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.animation.track = Some(track_index);
                                this.animation.clear_keys();
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .w(px(58.))
                                .flex_none()
                                .text_color(rgb(theme::get().disabled))
                                .child(track.kind_label()),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(if muted { theme::get().disabled } else { theme::get().text }))
                                .child(track.path.clone()),
                        ),
                )
                .child(scrub_area(
                    div()
                        .when(editable && track.kind == "audio", |area| self.sound_target(area, track_index, cx))
                        .relative()
                        .flex_1()
                        .h_full()
                        .when(muted, |area| area.bg(rgb(theme::get().window)))
                        .when(editable && active, |area| area.bg(rgb(theme::get().control)))
                        .children(marks)
                        .children(keys)
                        .child(playhead()),
                    format!("timeline:track:{track_index}"),
                    cx,
                ))
        }).collect::<Vec<_>>();
        let skipped = clip.tracks.iter().filter(|track| !track.previewed).count();
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(theme::tall(22.))
                    .flex_none()
                    .w_full()
                    .flex()
                    .bg(rgb(theme::get().chrome))
                    .border_b_1()
                    .border_color(rgb(theme::get().border))
                    .child(
                        div()
                            .w(px(NAME_COLUMN))
                            .flex_none()
                            .px_2()
                            .flex()
                            .items_center()
                            .text_size(theme::text(11.))
                            .text_color(rgb(theme::get().muted))
                            .child(match (clip.tracks.len(), skipped) {
                                _ if self.animation.curves => {
                                    let count = clip.tracks.iter().filter(|track| track.kind == "bezier").count();
                                    format!("{count} courbe{}", if count > 1 { "s" } else { "" })
                                }
                                (0, _) => "Aucune piste".to_owned(),
                                (count, 0) => format!("{count} pistes"),
                                (count, 1) => format!("{count} pistes · 1 non jouée"),
                                (count, skipped) => format!("{count} pistes · {skipped} non jouées"),
                            }),
                    )
                    .child(scrub_area(ruler, "timeline".into(), cx)),
            )
            .when(self.animation.curves, |timeline| timeline.child(self.curve_area(clip, cx)))
            .when(!self.animation.curves, |timeline| timeline.child(
                div()
                    .id("animation-tracks")
                    .track_scroll(&self.animation.scroll)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .children(rows),
            ))
    }
}

fn seconds(time: f64) -> String {
    format!("{time:.2}").replace('.', ",")
}

/// The row under the toolbar for the selected track, key or new track.
fn strip_row() -> Div {
    div()
        .h(theme::tall(32.))
        .flex_none()
        .w_full()
        .px_2()
        .flex()
        .items_center()
        .gap_2()
        .overflow_hidden()
        .bg(rgb(theme::get().panel))
        .border_b_1()
        .border_color(rgb(theme::get().border))
        .text_size(theme::text(11.))
}

/// The same row, on several lines where the panel is under the view only, as in
/// the Godot interface.
fn wrapping_strip() -> Div {
    strip_row().when(theme::godot(), |strip| strip.h_auto().min_h(theme::tall(32.)).py(px(4.)).flex_wrap())
}

/// Three decimals, without a sign on a value that rounds to zero.
fn decimals(value: f64) -> String {
    let text = format!("{value:.3}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| matches!(c, '0' | '.')) => rest.to_owned(),
        _ => text,
    }
}

/// A ruler step that gives at most ten labels.
fn tick_step(length: f64) -> f64 {
    [0.01, 0.05, 0.1, 0.25, 0.5, 1., 2., 5., 10., 30., 60.]
        .into_iter()
        .find(|step| length / step <= 10.)
        .unwrap_or(120.)
}

pub(super) fn verify_animation(
    entity: &gpui::WeakEntity<Workbench>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    use crate::{TestInput, run_test_input};
    entity
        .update(cx, |this, cx| {
            this.reveal_panel(Panel::Output, cx);
            this.reveal_panel(Panel::Animation, cx);
            let dock = this.layout.dock.as_ref().unwrap();
            assert!(dock.contains(Panel::Output) && dock.shows(Panel::Animation));
            assert!(this.panel_shown(Panel::Viewport));
        })
        .unwrap();
    window.draw(cx).clear(cx);
    let clip = entity
        .update(cx, |this, _| this.animation.verify_points["clip:walk"])
        .unwrap();
    run_test_input(TestInput::Click(clip), window, cx);
    window.draw(cx).clear(cx);
    let timeline = entity
        .update(cx, |this, _| {
            assert_eq!(this.animation.clip.as_deref(), Some("walk"));
            assert!(!this.animation.previewing);
            this.test.points["timeline"]
        })
        .unwrap();
    // The ruler's center is half of the clip.
    run_test_input(TestInput::Click(timeline), window, cx);
    entity
        .update(cx, |this, _| assert!(this.animation.previewing))
        .unwrap();
    println!("ANIMATION PANEL PASS shared the bottom dock with Output and scrubbed walk");
}

pub(super) fn verify_keys(
    step: &str,
    entity: &gpui::WeakEntity<Workbench>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    use crate::{TestInput, run_test_input};
    let point = |name: &str, cx: &mut gpui::App| {
        entity
            .update(cx, |this, _| {
                *this
                    .animation
                    .verify_points
                    .get(name)
                    .unwrap_or_else(|| panic!("{name} was not drawn"))
            })
            .unwrap()
    };
    window.draw(cx).clear(cx);
    match step {
        "delete" => {
            entity
                .update(cx, |this, cx| this.reveal_panel(Panel::Animation, cx))
                .unwrap();
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("clip:walk", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("key:0:3", cx)), window, cx);
            window.draw(cx).clear(cx);
            entity
                .update(cx, |this, _| {
                    assert!(this.keys_editable(), "walk is saved in enemy.tscn");
                    assert_eq!((this.animation.track, this.animation.selected.as_slice()), (Some(0), &[(0, 3)][..]));
                })
                .unwrap();
            run_test_input(TestInput::Click(point("delete", cx)), window, cx);
        }
        "move" => {
            let start = point("key:0:2", cx);
            let distance = entity
                .update(cx, |this, _| {
                    let clip = this.animation.current().unwrap().1;
                    this.animation.timeline.size.width * (clip.step / clip.length) as f32
                })
                .unwrap();
            run_test_input(
                TestInput::Drag {
                    start,
                    end: start + gpui::point(distance, px(0.)),
                    cancel: false,
                    snap: false,
                },
                window,
                cx,
            );
        }
        "pick" => {
            entity
                .update(cx, |this, cx| this.reveal_panel(Panel::Animation, cx))
                .unwrap();
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("clip:walk", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("key:0:2", cx)), window, cx);
            entity
                .update(cx, |this, _| {
                    assert_eq!((this.animation.track, this.animation.selected.as_slice()), (Some(0), &[(0, 2)][..]));
                    assert!(this.animation.pending_key.is_some(), "selecting one key asks Godot for its value");
                })
                .unwrap();
            return;
        }
        "track-add" => {
            entity
                .update(cx, |this, cx| this.reveal_panel(Panel::Animation, cx))
                .unwrap();
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("clip:walk", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("add-track", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("track-kind:Position", cx)), window, cx);
        }
        "multi" => {
            // Shift adds the same key of the next track. Dragging moves both by one step.
            run_test_input(TestInput::Click(point("key:0:6", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::ShiftClick(point("key:1:6", cx)), window, cx);
            window.draw(cx).clear(cx);
            let (start, distance) = entity
                .update(cx, |this, _| {
                    assert_eq!(this.animation.selected, [(0, 6), (1, 6)]);
                    let clip = this.animation.current().unwrap().1;
                    let distance = this.animation.timeline.size.width * (clip.step / clip.length) as f32;
                    (this.animation.verify_points["key:0:6"], distance)
                })
                .unwrap();
            run_test_input(
                TestInput::Drag { start, end: start + gpui::point(distance, px(0.)), cancel: false, snap: false },
                window,
                cx,
            );
        }
        "clip-new" | "clip-length" | "clip-loop" | "clip-rename" | "clip-duplicate" | "clip-delete" => {
            let typed = |name: &str, text: &'static str, window: &mut gpui::Window, cx: &mut gpui::App| {
                window.draw(cx).clear(cx);
                run_test_input(TestInput::Click(point(name, cx)), window, cx);
                crate::test_text(text, window, cx);
                crate::test_key("enter", window, cx);
            };
            match step {
                "clip-new" => {
                    entity.update(cx, |this, cx| this.reveal_panel(Panel::Animation, cx)).unwrap();
                    window.draw(cx).clear(cx);
                    run_test_input(TestInput::Click(point("clip:walk", cx)), window, cx);
                    typed("clip-add", "saut", window, cx);
                }
                "clip-length" => typed("clip-length", "0,5", window, cx),
                "clip-loop" => run_test_input(TestInput::Click(point("clip-loop:1", cx)), window, cx),
                "clip-rename" => typed("clip-rename", "bond", window, cx),
                "clip-duplicate" => {
                    run_test_input(TestInput::Click(point("clip:walk", cx)), window, cx);
                    typed("clip-duplicate", "marche", window, cx);
                }
                _ => {
                    run_test_input(TestInput::Click(point("clip:idle", cx)), window, cx);
                    window.draw(cx).clear(cx);
                    run_test_input(TestInput::Click(point("clip-delete", cx)), window, cx);
                }
            }
        }
        "bezier-add" => {
            entity.update(cx, |this, cx| this.reveal_panel(Panel::Animation, cx)).unwrap();
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("clip:walk", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("add-track", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("curve-mode", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("property-filter", cx)), window, cx);
        }
        "bezier-pick" => {
            crate::test_text("target y", window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("property:target_position:y", cx)), window, cx);
        }
        "bezier-out" | "bezier-height" => {
            let (field, text) = if step == "bezier-out" { ("keyfield:3", "0,5") } else { ("keyfield:4", "0,2") };
            run_test_input(TestInput::Click(point(field, cx)), window, cx);
            crate::test_text(text, window, cx);
            crate::test_key("enter", window, cx);
        }
        "bezier-mirror" => run_test_input(TestInput::Click(point("handle-mode:3", cx)), window, cx),
        "curves-second" => {
            // The playhead goes to 0.8 s through the ruler, then + Clé adds the second key there.
            let target = entity
                .update(cx, |this, _| {
                    let clip = this.animation.current().unwrap().1;
                    let bounds = this.animation.timeline;
                    gpui::point(bounds.origin.x + bounds.size.width * (0.8 / clip.length) as f32, bounds.center().y)
                })
                .unwrap();
            run_test_input(TestInput::Click(target), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("insert", cx)), window, cx);
        }
        "curves-key" => {
            run_test_input(TestInput::Click(point("curves", cx)), window, cx);
            window.draw(cx).clear(cx);
            let (start, end) = entity
                .update(cx, |this, _| {
                    assert!(this.animation.curves, "the curve view is open");
                    let (_, clip) = this.animation.current().unwrap();
                    let index = clip.tracks.len() - 1;
                    let track = curves::CurveTrack::from_track(index, &clip.tracks[index]).expect("a Bézier track");
                    let view = this.animation.curve_view.expect("the curve view was drawn");
                    let start = this.animation.verify_points[&format!("curve-key:{index}:1")];
                    // One step to the right and 30 pixels up.
                    let end = start + gpui::point(px(view.width * (clip.step / clip.length) as f32), px(-30.));
                    let original = track.keys[1];
                    let snapped = ((original.time + clip.step) / clip.step + 0.5).floor() * clip.step;
                    let lift = view.value_at(f32::from(end.y)) - view.value_at(f32::from(start.y));
                    this.test.curve = Some(curves::BezierKey { time: snapped, value: original.value + lift, ..original });
                    (start, end)
                })
                .unwrap();
            run_test_input(TestInput::Drag { start, end, cancel: false, snap: false }, window, cx);
        }
        "curves-handle" => {
            let start = point("curve-in", cx);
            let end = start + gpui::point(px(-20.), px(24.));
            // Escape during a drag leaves the curve as it was.
            run_test_input(TestInput::Drag { start, end, cancel: true, snap: false }, window, cx);
            entity
                .update(cx, |this, _| {
                    assert!(this.animation.curve_drag.is_none() && this.animation.pending_keys.is_none(), "{}", this.status);
                    println!("CURVES CANCEL PASS escape dropped the handle drag");
                    let (_, clip) = this.animation.current().unwrap();
                    let index = clip.tracks.len() - 1;
                    let track = curves::CurveTrack::from_track(index, &clip.tracks[index]).unwrap();
                    let view = this.animation.curve_view.unwrap();
                    let mut expected = track.keys[1];
                    let dt = view.time_at(f32::from(end.x)) - view.time_at(f32::from(start.x));
                    let dv = view.value_at(f32::from(end.y)) - view.value_at(f32::from(start.y));
                    expected.in_handle = [(expected.in_handle[0] + dt).min(0.), expected.in_handle[1] + dv];
                    expected.out_handle = curves::follow_partner(track.mode(1), expected.in_handle, expected.out_handle);
                    this.test.curve = Some(expected);
                })
                .unwrap();
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Drag { start, end, cancel: false, snap: false }, window, cx);
        }
        "player-add" => {
            entity.update(cx, |this, cx| this.reveal_panel(Panel::Animation, cx)).unwrap();
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("player-add", cx)), window, cx);
        }
        "player-clip" => {
            run_test_input(TestInput::Click(point("clip-add", cx)), window, cx);
            crate::test_text("apparition", window, cx);
            crate::test_key("enter", window, cx);
        }
        "track-key" => run_test_input(TestInput::Click(point("insert", cx)), window, cx),
        "track-property" => {
            run_test_input(TestInput::Click(point("add-track", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("property-filter", cx)), window, cx);
        }
        "track-property-pick" => {
            crate::test_text("target pos", window, cx);
            window.draw(cx).clear(cx);
            entity
                .update(cx, |this, _| {
                    let (_, properties) = this.animation.properties.as_ref().unwrap();
                    let matches = filter_properties(properties, "target pos", false);
                    assert_eq!(matches.first().map(|p| p.name.as_str()), Some("target_position"));
                })
                .unwrap();
            run_test_input(TestInput::Click(point("property:target_position", cx)), window, cx);
        }
        "track-interp" => {
            let last = entity
                .update(cx, |this, _| this.animation.current().unwrap().1.tracks.len() - 1)
                .unwrap();
            run_test_input(TestInput::Click(point(&format!("track:{last}"), cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("interp:0", cx)), window, cx);
        }
        "track-up" => run_test_input(TestInput::Click(point("track-up", cx)), window, cx),
        "track-remove" => {
            // The user scrolls back to the first track.
            entity.update(cx, |this, _| this.animation.scroll.scroll_to_item(0)).unwrap();
            window.draw(cx).clear(cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("track:0", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("track-remove", cx)), window, cx);
        }
        "value" | "time" => {
            let (field, text) = if step == "value" { ("keyfield:1", "0.75") } else { ("keyfield:time", "0,05") };
            run_test_input(TestInput::Click(point(field, cx)), window, cx);
            crate::test_text(text, window, cx);
            crate::test_key("enter", window, cx);
        }
        _ => {
            // The second key left this time when it moved.
            let target = entity
                .update(cx, |this, _| {
                    let clip = this.animation.current().unwrap().1;
                    let time = clip.tracks[0].keys[1] + clip.step;
                    let bounds = this.animation.timeline;
                    gpui::point(
                        bounds.origin.x + bounds.size.width * (time / clip.length) as f32,
                        bounds.center().y,
                    )
                })
                .unwrap();
            run_test_input(TestInput::Click(target), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("track:0", cx)), window, cx);
            window.draw(cx).clear(cx);
            run_test_input(TestInput::Click(point("insert", cx)), window, cx);
        }
    }
    entity
        .update(cx, |this, _| {
            let waiting = if matches!(step, "track-property" | "bezier-add") {
                this.animation.pending_properties.is_some()
            } else if step == "player-add" {
                this.pending_reload.is_some()
            } else {
                this.animation.pending_keys.is_some()
            };
            assert!(waiting, "{step} sent no request: {}", this.status)
        })
        .unwrap();
}

pub(super) fn click_animation_button(
    name: &'static str,
    entity: &gpui::WeakEntity<Workbench>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    window.draw(cx).clear(cx);
    let point = entity
        // Play and pause share one button.
        .update(cx, |this, _| this.animation.verify_points[if name == "pause" { "play" } else { name }])
        .unwrap();
    crate::run_test_input(crate::TestInput::Click(point), window, cx);
    entity
        .update(cx, |this, _| match name {
            "play" => assert!(this.animation.playing.is_some()),
            "pause" => assert!(this.animation.playing.is_none() && this.animation.previewing),
            _ => assert!(!this.animation.previewing),
        })
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_properties_by_every_word_in_order() {
        let list: Vec<PropertyChoice> = ["position", "target_position", "enabled", "debug_shape_custom_color"]
            .map(|name| PropertyChoice { name: name.into(), kind: "Vector3".into(), value: true, curve: false })
            .into();
        let names = |filter| filter_properties(&list, filter, false).iter().map(|p| p.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("pos"), ["position", "target_position"]);
        assert_eq!(names("Target POS"), ["target_position"]);
        assert_eq!(names("color debug"), ["debug_shape_custom_color"]);
        assert_eq!(names(""), ["position", "target_position", "enabled", "debug_shape_custom_color"]);
        assert!(names("missing").is_empty());
        let components = [("position", true, false), ("position:y", false, true), ("light_energy", true, true)]
            .map(|(name, value, curve)| PropertyChoice { name: name.into(), kind: String::new(), value, curve });
        let curves: Vec<_> = filter_properties(&components, "", true).iter().map(|p| p.name.as_str()).collect();
        assert_eq!(curves, ["position:y", "light_energy"]);
    }

    fn player(path: &str, autoplay: &str, clips: &[&str]) -> Player {
        Player {
            path: path.into(),
            autoplay: autoplay.into(),
            animations: clips
                .iter()
                .map(|name| Clip {
                    name: (*name).into(),
                    length: 1.,
                    looped: false,
                    step: 0.1,
                    resource: None,
                    loop_mode: 0,
                    library: String::new(),
                    library_resource: None,
                    tracks: vec![],
                })
                .collect(),
            libraries: vec![],
        }
    }

    #[test]
    fn suggests_free_names_in_the_saved_default_library() {
        let mut robot = player("Robot", "", &["walk", "walk_copie", "extra/walk_copie"]);
        assert!(robot.new_clip_library().is_none(), "nothing is saved in the scene");
        robot.libraries = vec![
            LibraryInfo { name: "extra".into(), resource: Some("Library_2".into()) },
            LibraryInfo { name: String::new(), resource: Some("Library_1".into()) },
        ];
        assert_eq!(robot.new_clip_library().unwrap().resource.as_deref(), Some("Library_1"));
        assert_eq!(robot.free_name("", "walk_copie"), "walk_copie_2");
        assert_eq!(robot.free_name("", "jump"), "jump");
        assert_eq!(robot.free_name("extra", "walk_copie"), "walk_copie_2");
        robot.libraries[1].resource = None;
        assert_eq!(robot.new_clip_library().unwrap().name, "extra");
    }

    #[test]
    fn prefers_autoplay_then_skips_reset_and_keeps_choices() {
        let mut animation = Animation::default();
        animation.set_players(vec![
            player("A", "", &["RESET", "idle", "walk"]),
            player("B", "spin", &["RESET", "spin"]),
        ]);
        assert_eq!((animation.player.as_deref(), animation.clip.as_deref()), (Some("A"), Some("idle")));
        animation.choose_player(Some("B".into()));
        assert_eq!(animation.clip.as_deref(), Some("spin"));
        animation.clip = Some("RESET".into());
        animation.previewing = true;
        animation.set_players(vec![player("B", "spin", &["RESET", "spin"])]);
        assert_eq!((animation.player.as_deref(), animation.clip.as_deref()), (Some("B"), Some("RESET")));
        assert!(!animation.previewing);
        animation.set_players(vec![player("C", "", &[])]);
        assert_eq!((animation.player.as_deref(), animation.clip.as_deref()), (Some("C"), None));
        assert!(animation.current().is_none());
    }

    #[test]
    fn reads_players_reported_by_godot() {
        let players: Vec<Player> = serde_json::from_str(
            r#"[{"path": "Enemy/AnimationPlayer", "local": false, "autoplay": "",
                "animations": [{"name": "walk", "length": 1.2, "loop": true, "tracks": [
                    {"path": "Skeleton:hip", "type": "rotation", "keys": [0.0, 0.6], "previewed": true},
                    {"path": ".", "type": "method", "keys": [0.3], "previewed": false}]}]}]"#,
        )
        .unwrap();
        let clip = &players[0].animations[0];
        assert!(clip.looped && clip.tracks[0].previewed && !clip.tracks[1].previewed);
        assert_eq!(clip.tracks[0].kind_label(), "Rotation");
        assert_eq!(tick_step(1.2), 0.25);
        assert_eq!(tick_step(30.), 5.);
        assert_eq!(seconds(0.5), "0,50");
        assert_eq!((decimals(-0.0001), decimals(-0.25), decimals(1.0)), ("0.000".into(), "-0.250".into(), "1.000".into()));
    }
}
