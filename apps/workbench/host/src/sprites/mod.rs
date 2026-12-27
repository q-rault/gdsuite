//! The SpriteFrames panel: the animations of an AnimatedSprite2D or 3D, drawn
//! image by image. Godot tells what each frame shows; the host writes the
//! scene. The window that cuts a sheet into frames also sets the region of a
//! texture: see `cutter`.

pub(crate) mod changes;
pub(crate) mod cutter;
mod panel;
mod slices;

use crate::commands::Command;
use crate::document::{SpriteClip, SpriteFrame, SpritePicture, SpriteTexture};
use crate::messages::Flow;
use crate::previews::decode_base64;
use crate::{Workbench, layout::Panel};
use crate::system::PathText as _;
use changes::{Change, Outcome};
use cutter::Cutter;
use gpui::{Context, RenderImage};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What is typed in the panel, or in the window that cuts an image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Field {
    Filter,
    ClipName,
    Speed,
    Duration,
    Cut(cutter::Number),
}

impl Field {
    /// Whether it takes any text, not only a calculation.
    pub(crate) fn text(self) -> bool {
        matches!(self, Self::Filter | Self::ClipName)
    }
}

/// An image of the project, to show and to look at.
pub(crate) struct Picture {
    /// In pixels, even when Godot sent a smaller copy.
    size: [f64; 2],
    pixels: image::RgbaImage,
    shown: Arc<RenderImage>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Sent {
    size: [f64; 2],
    png: String,
}

impl Sent {
    fn picture(self) -> Option<Arc<Picture>> {
        let pixels = image::load_from_memory(&decode_base64(&self.png)?).ok()?.to_rgba8();
        // A small image is enlarged here, so that its pixels stay sharp.
        let factor = (2048 / pixels.width().max(pixels.height()).max(1)).clamp(1, 8);
        let mut large = if factor > 1 {
            image::imageops::resize(&pixels, pixels.width() * factor, pixels.height() * factor, image::imageops::FilterType::Nearest)
        } else {
            pixels.clone()
        };
        for pixel in large.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let shown = Arc::new(RenderImage::new(vec![image::Frame::new(large)]));
        Some(Arc::new(Picture { size: self.size, pixels, shown }))
    }
}

#[derive(Clone, Debug, Deserialize)]
struct Shot {
    /// The key of its image, or empty.
    picture: String,
    region: [f64; 4],
    label: String,
    duration: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct Clip {
    name: String,
    speed: f64,
    looped: i64,
    frames: Vec<Shot>,
}

/// What Godot tells of a node's SpriteFrames.
#[derive(Debug, Deserialize)]
pub(crate) struct Shown {
    path: String,
    present: bool,
    readonly: String,
    /// The file that holds it, or empty for the scene, and its name there.
    file: String,
    set: String,
    autoplay: String,
    clips: Vec<Clip>,
    pictures: HashMap<String, Sent>,
}

#[derive(Debug, Deserialize)]
struct NamedPicture {
    #[serde(flatten)]
    file: SpritePicture,
    picture: String,
}

/// Images that Godot looked at, for new frames or for the window that cuts them.
#[derive(Debug, Deserialize)]
pub(crate) struct PictureFiles {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    files: Vec<NamedPicture>,
    #[serde(default)]
    pictures: HashMap<String, Sent>,
}

enum Wanted {
    Frames { clip: String, at: usize },
    Sheet { clip: String, at: usize },
}

struct Play {
    backwards: bool,
    /// When the next frame shows.
    due: Instant,
}

/// What ⌘C keeps, with the scene or the file its textures are written in.
#[derive(Clone)]
struct Copied {
    holder: String,
    /// None for frames alone.
    name: Option<String>,
    clip: SpriteClip,
    /// The same frames for another scene.
    portable: Vec<SpriteFrame>,
}

#[derive(Clone, Copy, Debug)]
struct FrameDrag(usize);

#[derive(Default)]
pub(crate) struct Sprites {
    pub(crate) awaited: bool,
    path: Option<String>,
    present: bool,
    readonly: String,
    file: String,
    set: String,
    autoplay: String,
    clips: Vec<Clip>,
    pictures: HashMap<String, Arc<Picture>>,
    /// The scene changed: Godot is asked again.
    pub(crate) stale: bool,
    asked: Option<String>,
    /// The changes to come, one at a time.
    queue: VecDeque<Change>,
    /// What to show once the last change came back.
    next: Option<Outcome>,
    clip: Option<String>,
    chosen: Vec<usize>,
    /// Whether the last click was among the animations: ⌘C and Delete mean them.
    on_clips: bool,
    /// A click in the panel: the keys are for it.
    pub(crate) active: bool,
    zoom: Option<f32>,
    filter: String,
    wanted: Option<(u64, Wanted)>,
    play: Option<Play>,
    ticket: u64,
    copied: Option<Copied>,
    pub(crate) cutter: Option<Cutter>,
}

impl Sprites {
    fn shown(&self) -> Option<&Clip> {
        self.clips.iter().find(|clip| Some(&clip.name) == self.clip.as_ref())
    }

    fn editable(&self) -> bool {
        self.present && self.readonly.is_empty()
    }

    /// The first chosen frame, or the first one.
    fn at(&self) -> usize {
        self.chosen.first().copied().unwrap_or(0)
    }

    fn keep(&mut self, pictures: HashMap<String, Sent>) {
        self.pictures.extend(pictures.into_iter().filter_map(|(key, sent)| Some((key, sent.picture()?))));
    }

    fn receive(&mut self, shown: Shown) {
        let Shown { path, present, readonly, file, set, autoplay, clips, pictures } = shown;
        self.keep(pictures);
        if self.path.as_ref() != Some(&path) {
            (self.clip, self.next) = (None, None);
            self.chosen.clear();
        }
        (self.path, self.present, self.readonly, self.file, self.set, self.autoplay, self.clips) = (Some(path), present, readonly, file, set, autoplay, clips);
        self.settle();
    }

    /// Shows what the last change made, and nothing that is gone.
    fn settle(&mut self) {
        if let Some(next) = self.next.take() {
            (self.clip, self.chosen) = (next.clip, next.chosen);
        }
        if self.shown().is_none() {
            let first = self.clips.iter().find(|clip| clip.name == self.autoplay).or(self.clips.first());
            self.clip = first.map(|clip| clip.name.clone());
            self.chosen.clear();
        }
        let count = self.shown().map_or(0, |clip| clip.frames.len());
        self.chosen.retain(|frame| *frame < count);
    }
}

impl Workbench {
    /// The selected AnimatedSprite2D or 3D.
    pub(crate) fn sprite_node(&self) -> Option<String> {
        let [path] = self.selected_paths.as_slice() else { return None };
        self.nodes.iter().any(|row| &row.path == path && matches!(row.class.as_str(), "AnimatedSprite2D" | "AnimatedSprite3D")).then(|| path.clone())
    }

    /// Follows the selected node while the panel shows, and writes the next change.
    pub(crate) fn follow_sprites(&mut self) {
        self.follow_cutter();
        if !self.panel_shown(Panel::SpriteFrames) {
            self.stop_sprite();
            self.sprites.asked = None;
            return;
        }
        if self.busy() {
            return;
        }
        let node = self.sprite_node();
        if self.sprites.play.is_some() && self.sprites.path != node {
            self.stop_sprite();
        }
        let sprites = &mut self.sprites;
        let Some(path) = node else {
            if sprites.path.take().is_some() {
                sprites.clips.clear();
                sprites.queue.clear();
                (sprites.present, sprites.clip) = (false, None);
            }
            sprites.asked = None;
            return;
        };
        if sprites.asked.as_ref() != Some(&path) || std::mem::take(&mut sprites.stale) {
            let request = json!({ "path": path, "pictures": sprites.pictures.keys().collect::<Vec<_>>() });
            sprites.asked = Some(path);
            sprites.stale = false;
            sprites.awaited = true;
            self.send(&format!("sprite_frames {request}"));
            return;
        }
        if !sprites.awaited
            && self.properties.pending_edit.is_none()
            && let Some(change) = self.sprites.queue.pop_front()
            && let Err(error) = self.write_sprite_change(change)
        {
            // The next changes were made for a SpriteFrames that had this one.
            self.sprites.queue.clear();
            self.status = error;
        }
    }

    fn write_sprite_change(&mut self, change: Change) -> Result<(), String> {
        let sprites = &self.sprites;
        let mut clips = self.document.sprite_frames(&sprites.file, &sprites.set)?;
        let same = clips.len() == sprites.clips.len()
            && clips.iter().all(|clip| sprites.clips.iter().any(|shown| shown.name == clip.name && shown.frames.len() == clip.frames.len()));
        if !same {
            return Err("Le SpriteFrames du fichier diffère de celui que Godot a chargé. Il reste intact.".into());
        }
        let outcome = change.apply(&mut clips)?;
        let edit = self.document.set_sprite_frames(&sprites.file, &sprites.set, clips, outcome.renamed.as_ref(), &self.selected_paths)?;
        let written = edit.is_some();
        if let Some(edit) = edit {
            self.stage_edit(edit)?;
        }
        self.sprites.next = Some(outcome);
        if !written {
            self.sprites.settle();
        }
        Ok(())
    }

    /// Asks for a change of the shown SpriteFrames.
    pub(super) fn change_sprite(&mut self, change: Change) {
        if self.sprites.editable() {
            self.stop_sprite();
            self.sprites.queue.push_back(change);
        } else {
            self.status = self.sprites.readonly.clone();
        }
    }

    pub(crate) fn on_sprite_frames(&mut self, message: Shown, cx: &mut Context<Self>) -> Flow {
        if self.sprites.asked.as_ref() == Some(&message.path) {
            self.sprites.awaited = false;
            self.sprites.receive(message);
        }
        cx.notify();
        Flow::Continue(())
    }

    /// Asks Godot how the scene names these images, before they become frames.
    fn ask_pictures(&mut self, files: &[String], wanted: Wanted) {
        if !self.sprites.editable() {
            self.status = self.sprites.readonly.clone();
            return;
        }
        let request = self.properties.next_request();
        let pixels = matches!(wanted, Wanted::Sheet { .. });
        self.sprites.wanted = Some((request, wanted));
        self.send(&format!("picture_files {}", json!({ "request": request, "files": files, "pixels": pixels, "pictures": self.sprites.pictures.keys().collect::<Vec<_>>() })));
    }

    pub(crate) fn on_picture_files(&mut self, message: PictureFiles, cx: &mut Context<Self>) -> Flow {
        let PictureFiles { request, error, files, pictures } = message;
        let Some((_, wanted)) = self.sprites.wanted.take_if(|(asked, _)| *asked == request) else { return Flow::Break(None) };
        self.sprites.keep(pictures);
        match (error, wanted) {
            (Some(error), _) => self.status = error,
            (None, Wanted::Frames { clip, at }) => {
                let frames = files.into_iter().map(|file| SpriteFrame { texture: SpriteTexture::File(file.file), duration: 1. }).collect();
                self.change_sprite(Change::Insert { clip, at, frames });
            }
            (None, Wanted::Sheet { clip, at }) => {
                if let Some(NamedPicture { file, picture }) = files.into_iter().next()
                    && let Some(picture) = self.sprites.pictures.get(&picture).cloned()
                {
                    self.stop_sprite();
                    self.number_input = None;
                    self.status.clear();
                    self.sprites.cutter = Some(Cutter::sheet(file, picture, clip, at));
                }
            }
        }
        cx.notify();
        Flow::Continue(())
    }

    /// Images of the project for the shown animation: new frames before `at`,
    /// or a sheet to cut, as Godot does when ⌘ is held.
    fn drop_pictures(&mut self, files: &[String], at: Option<usize>, sheet: bool) {
        let Some(clip) = self.sprites.shown() else {
            self.status = "Créez d’abord une animation.".into();
            return;
        };
        let (at, clip) = (at.unwrap_or(clip.frames.len()), clip.name.clone());
        self.ask_pictures(files, if sheet { Wanted::Sheet { clip, at } } else { Wanted::Frames { clip, at } });
    }

    /// Asks for images of the project with the system's window.
    fn choose_pictures(&mut self, sheet: bool, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: !sheet, prompt: Some("Ouvrir".into()) });
        cx.spawn(async move |entity, cx| {
            let Ok(Ok(Some(paths))) = answer.await else { return };
            let _ = entity.update(cx, |this, cx| {
                let files: Option<Vec<String>> =
                    paths.iter().map(|path| Some(format!("res://{}", path.strip_prefix(this.files.root()).ok()?.slashed()))).collect();
                match files {
                    Some(files) => this.drop_pictures(&files, None, sheet),
                    None => this.status = "Cette image n’est pas dans le projet ouvert.".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Frames of the shown animation, without any image.
    fn insert_empty(&mut self, after: bool) {
        let Some(clip) = self.sprites.shown() else { return };
        let (count, clip) = (clip.frames.len(), clip.name.clone());
        let at = if after { self.sprites.chosen.iter().max().map(|frame| frame + 1) } else { self.sprites.chosen.iter().min().copied() };
        let frame = SpriteFrame { texture: SpriteTexture::Kept("null".into()), duration: 1. };
        self.change_sprite(Change::Insert { clip, at: at.unwrap_or(count), frames: vec![frame] });
    }

    fn move_frames(&mut self, right: bool) {
        let Some(clip) = self.sprites.shown() else { return };
        let (count, clip) = (clip.frames.len(), clip.name.clone());
        let frames = self.sprites.chosen.clone();
        let (Some(first), Some(last)) = (frames.iter().min().copied(), frames.iter().max().copied()) else { return };
        if right && last + 1 < count {
            self.change_sprite(Change::Move { clip, frames, to: last + 2 });
        } else if !right && first > 0 {
            self.change_sprite(Change::Move { clip, frames, to: first - 1 });
        }
    }

    fn remove_sprites(&mut self) {
        let Some(clip) = self.sprites.clip.clone() else { return };
        if self.sprites.on_clips {
            self.change_sprite(Change::RemoveClip(clip));
        } else if !self.sprites.chosen.is_empty() {
            self.change_sprite(Change::Remove { clip, frames: self.sprites.chosen.clone() });
        }
    }

    /// Where the textures of the shown SpriteFrames are written.
    fn sprite_holder(&self) -> String {
        if self.sprites.file.is_empty() { self.scene.clone() } else { self.sprites.file.clone() }
    }

    fn copy_sprites(&mut self) -> Result<(), String> {
        let sprites = &self.sprites;
        let clips = self.document.sprite_frames(&sprites.file, &sprites.set)?;
        let mut clip = clips.into_iter().find(|clip| Some(&clip.name) == sprites.clip.as_ref()).ok_or("Choisissez d’abord une animation.")?;
        let name = sprites.on_clips.then(|| clip.name.clone());
        if name.is_none() {
            let mut chosen = sprites.chosen.clone();
            chosen.sort_unstable();
            clip.frames = chosen.iter().filter_map(|frame| clip.frames.get(*frame).cloned()).collect();
            if clip.frames.is_empty() {
                return Err("Choisissez d’abord une image.".into());
            }
        }
        self.status = match (&name, clip.frames.len()) {
            (Some(name), _) => format!("Animation {name} copiée."),
            (None, 1) => "1 image copiée.".into(),
            (None, count) => format!("{count} images copiées."),
        };
        let portable = self.document.portable_frames(&sprites.file, &clip.frames);
        self.sprites.copied = Some(Copied { holder: self.sprite_holder(), name, clip, portable });
        Ok(())
    }

    fn paste_sprites(&mut self) {
        let Some(Copied { holder, name, mut clip, portable }) = self.sprites.copied.clone() else {
            self.status = "Copiez d’abord une animation ou des images.".into();
            return;
        };
        if holder != self.sprite_holder() {
            if portable.len() < clip.frames.len() {
                self.status = "Certaines images n’existent que dans l’autre scène : elles ne sont pas collées.".into();
            }
            clip.frames = portable;
        }
        if name.is_some() {
            self.change_sprite(Change::PasteClip(clip));
        } else if let Some(shown) = self.sprites.shown() {
            let (name, count) = (shown.name.clone(), shown.frames.len());
            self.change_sprite(Change::Insert { clip: name, at: count, frames: clip.frames });
        }
    }

    /// Whether a command of the editor means the panel, where the last click was.
    pub(crate) fn sprite_command(&mut self, command: Command, modifiers: gpui::Modifiers, cx: &mut Context<Self>) -> bool {
        if !self.sprites.active || !self.panel_shown(Panel::SpriteFrames) {
            return false;
        }
        // With the keys of Workbench, ⇧D and ⇧A are commands of the scene.
        let from_start = modifiers.shift && !crate::keys::command(modifiers);
        let result = match command {
            Command::Duplicate | Command::AddNode if from_start => {
                self.play_sprite(command == Command::AddNode, true, cx);
                Ok(())
            }
            Command::Delete => {
                self.remove_sprites();
                Ok(())
            }
            Command::CopyNodes => self.copy_sprites(),
            Command::CutNodes => self.copy_sprites().map(|()| self.remove_sprites()),
            Command::PasteNodes => {
                self.paste_sprites();
                Ok(())
            }
            Command::Duplicate => {
                if let Some(clip) = self.sprites.clip.clone() {
                    self.change_sprite(Change::DuplicateClip(clip));
                }
                Ok(())
            }
            Command::PlayAnimation => {
                self.play_sprite(false, false, cx);
                Ok(())
            }
            Command::StopAnimation => {
                self.stop_sprite();
                Ok(())
            }
            _ => return false,
        };
        if let Err(error) = result {
            self.status = error;
        }
        cx.notify();
        true
    }

    /// Godot's keys of its SpriteFrames panel.
    pub(crate) fn sprite_key(&mut self, key: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        if !self.sprites.active || !self.panel_shown(Panel::SpriteFrames) || self.typing() {
            return false;
        }
        let held = (crate::keys::command(key.modifiers), key.modifiers.alt, key.modifiers.shift);
        match (key.key.as_str(), held) {
            ("d", (false, false, from)) => self.play_sprite(false, from, cx),
            ("a", (false, false, from)) => self.play_sprite(true, from, cx),
            ("s", (false, false, false)) => self.stop_sprite(),
            ("left", (false, true, false)) => self.insert_empty(false),
            ("right", (false, true, false)) => self.insert_empty(true),
            ("left", (true, false, false)) => self.move_frames(false),
            ("right", (true, false, false)) => self.move_frames(true),
            ("left" | "right", (false, false, false)) if !self.sprites.on_clips => {
                let count = self.sprites.shown().map_or(0, |clip| clip.frames.len());
                let at = self.sprites.at();
                let next = if key.key == "left" { at.saturating_sub(1) } else { (at + 1).min(count.saturating_sub(1)) };
                self.sprites.chosen = if count == 0 { Vec::new() } else { vec![next] };
            }
            _ => return false,
        }
        true
    }

    /// Plays the shown animation in the panel and in the view, from the chosen
    /// frame, or from its start.
    fn play_sprite(&mut self, backwards: bool, from_start: bool, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let Some(clip) = self.sprites.shown().filter(|clip| !clip.frames.is_empty()) else { return };
        let last = clip.frames.len() - 1;
        let (start, end) = if backwards { (last, 0) } else { (0, last) };
        let at = self.sprites.at();
        // An animation that ended starts again.
        let at = if from_start || self.sprites.chosen.is_empty() || clip.looped == 0 && at == end { start } else { at };
        self.sprites.chosen = vec![at];
        self.sprites.ticket += 1;
        let ticket = self.sprites.ticket;
        self.sprites.play = Some(Play { backwards, due: Instant::now() + self.sprite_time() });
        self.show_sprite(true);
        cx.spawn(async move |entity, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(8)).await;
                if !entity.update(cx, |this, cx| this.sprite_tick(ticket, cx)).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// How long the frame shown now lasts.
    fn sprite_time(&self) -> Duration {
        let frame = self.sprites.shown().and_then(|clip| Some(clip.frames.get(self.sprites.at())?.duration / clip.speed));
        Duration::from_secs_f64(frame.filter(|time| time.is_finite()).unwrap_or(3600.).clamp(0.001, 3600.))
    }

    fn sprite_tick(&mut self, ticket: u64, cx: &mut Context<Self>) -> bool {
        if self.sprites.ticket != ticket || self.sprites.play.is_none() {
            return false;
        }
        let now = Instant::now();
        let mut moved = false;
        while let Some(play) = self.sprites.play.as_ref().filter(|play| play.due <= now) {
            let (backwards, due) = (play.backwards, play.due);
            let next = self.sprites.shown().and_then(|clip| changes::next(self.sprites.at(), clip.frames.len(), clip.looped, backwards));
            let Some((at, backwards)) = next else {
                self.stop_sprite();
                cx.notify();
                return false;
            };
            self.sprites.chosen = vec![at];
            // Late by more than a moment, such as after the window slept: no race to catch up.
            let due = if now - due > Duration::from_millis(500) { now } else { due };
            self.sprites.play = Some(Play { backwards, due: due + self.sprite_time() });
            moved = true;
        }
        if moved {
            self.show_sprite(true);
            cx.notify();
        }
        true
    }

    fn stop_sprite(&mut self) {
        if self.sprites.play.take().is_some() {
            self.show_sprite(false);
        }
    }

    /// Shows the frame in the view, or the node as its scene has it.
    fn show_sprite(&mut self, playing: bool) {
        if let Some(path) = &self.sprites.path {
            let clip = self.sprites.clip.as_deref().filter(|_| playing).unwrap_or_default();
            let message = format!("sprite_show {}", json!({ "path": path, "clip": clip, "frame": self.sprites.at() }));
            self.send(&message);
        }
    }

    pub(crate) fn finish_sprite_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        let number = || crate::numbers::evaluate(text).ok_or("Entrez une valeur numérique valide.".to_owned());
        let clip = self.sprites.clip.clone();
        match (field, clip) {
            (Field::Cut(which), _) => return self.finish_cut(which, number()?),
            (Field::Filter, _) => self.sprites.filter = text.trim().to_owned(),
            (_, None) => return Err("Choisissez d’abord une animation.".into()),
            (Field::ClipName, Some(clip)) => self.change_sprite(Change::RenameClip(clip, text.to_owned())),
            (Field::Speed, Some(clip)) => self.change_sprite(Change::Speed(clip, number()?)),
            (Field::Duration, Some(clip)) => self.change_sprite(Change::Duration { clip, frames: self.sprites.chosen.clone(), value: number()? }),
        }
        Ok(())
    }

    /// Forgets what Godot had not answered.
    pub(crate) fn drop_sprite_requests(&mut self) {
        let sprites = &mut self.sprites;
        sprites.queue.clear();
        (sprites.asked, sprites.wanted, sprites.next, sprites.play) = (None, None, None, None);
        sprites.awaited = false;
        // It waits for an image that will not come.
        sprites.cutter = None;
    }

    /// The shown animation, how many frames it has, and the chosen ones, for the tests.
    pub(crate) fn sprite_probe(&self) -> (String, usize, Vec<usize>) {
        let shown = self.sprites.shown();
        (shown.map(|clip| clip.name.clone()).unwrap_or_default(), shown.map_or(0, |clip| clip.frames.len()), self.sprites.chosen.clone())
    }

    pub(crate) fn sprite_playing(&self) -> bool {
        self.sprites.play.is_some()
    }

    /// Whether every change reached the scene and came back, for the tests.
    pub(crate) fn sprites_settled(&self) -> bool {
        let sprites = &self.sprites;
        // The panel asks nothing while it is closed, or without a sprite.
        let asks = self.panel_shown(Panel::SpriteFrames) && self.sprite_node().is_some();
        let asked = sprites.asked == self.sprite_node() && !sprites.stale && !sprites.awaited;
        sprites.queue.is_empty() && sprites.wanted.is_none() && (!asks || asked) && !self.cutter_waits() && !self.busy()
    }
}
