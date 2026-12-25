//! Reads and writes the animations of a `SpriteFrames`, as Godot writes them:
//! one `animations` line that names a texture for each frame. The images a
//! frame needs come with it, and those it leaves go.

use super::{ExternalFile, FileText, SceneChange, SceneOperation, external, library, main_resource, owner_section, span, sub_resource, write_property};
use gdsyntax::resource::{self, AstNode, Section, Value};
use serde::Deserialize;
use std::ops::Range;

/// An image of the project, as a scene names it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(crate) struct Picture {
    pub(crate) kind: String,
    pub(crate) uid: String,
    pub(crate) path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Texture {
    /// What the file already holds: `ExtResource("…")`, `SubResource("…")` or `null`.
    Kept(String),
    File(Picture),
    /// A part of an image: x, y, width and height, in pixels.
    Part(Picture, [f64; 4]),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Frame {
    pub(crate) texture: Texture,
    pub(crate) duration: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Clip {
    pub(crate) name: String,
    pub(crate) speed: f64,
    /// 0 plays once, 1 starts again, 2 goes back and forth.
    pub(crate) looped: i64,
    pub(crate) frames: Vec<Frame>,
}

impl Clip {
    pub(crate) fn new(name: String) -> Self {
        Self { name, speed: 5., looped: 1, frames: Vec::new() }
    }
}

const UNREADABLE: &str = "Les animations de ce SpriteFrames ne se lisent pas. Il reste intact.";

/// The animations of the resource `set`, or of the `[resource]` of a file.
/// Godot leaves the line out for a lone, empty "default".
pub(super) fn read(text: &str, set: &str) -> Result<Vec<Clip>, String> {
    let Some(value) = owner_section(text, "", set)?.property("animations") else { return Ok(vec![Clip::new("default".into())]) };
    clips(&value).ok_or_else(|| UNREADABLE.into())
}

fn clips(value: &Value) -> Option<Vec<Clip>> {
    let get = |value: &Value, wanted: &str| value.entries().iter().find(|entry| entry.key().and_then(|key| key.as_str()).as_deref() == Some(wanted)).and_then(|entry| entry.value());
    value
        .items()
        .iter()
        .map(|clip| {
            let looped = get(clip, "loop")?;
            let frames = get(clip, "frames")?.items();
            Some(Clip {
                name: get(clip, "name")?.as_str()?,
                speed: get(clip, "speed")?.as_float()?,
                // A yes or a no, before Godot 4.8.
                looped: looped.as_bool().map(i64::from).or_else(|| looped.as_int())?,
                frames: frames
                    .iter()
                    .map(|frame| {
                        let texture = get(frame, "texture")?.syntax().text().to_string();
                        Some(Frame { texture: Texture::Kept(texture), duration: get(frame, "duration")?.as_float()? })
                    })
                    .collect::<Option<_>>()?,
            })
        })
        .collect()
}

/// A number as Godot writes it: 5.0, 0.3.
fn number(value: f64) -> String {
    let text = value.to_string();
    if text.contains('.') { text } else { format!("{text}.0") }
}

/// Godot keeps these in 32 bits.
fn single(value: f64) -> String {
    let text = (value as f32).to_string();
    if text.contains('.') { text } else { format!("{text}.0") }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The value of `animations`, with the text of each texture.
fn written(clips: &[Clip], newline: &str) -> String {
    let list = |items: Vec<String>| if items.is_empty() { "[]".to_owned() } else { format!("[{}]", items.join(", ")) };
    let clips = clips.iter().map(|clip| {
        let frames = clip.frames.iter().map(|frame| {
            let Texture::Kept(texture) = &frame.texture else { unreachable!("every image has its reference") };
            format!("{{{newline}\"duration\": {},{newline}\"texture\": {texture}{newline}}}", single(frame.duration))
        });
        format!(
            "{{{newline}\"frames\": {},{newline}\"loop\": {},{newline}\"name\": &{},{newline}\"speed\": {}{newline}}}",
            list(frames.collect()),
            clip.looped,
            quoted(&clip.name),
            number(clip.speed)
        )
    });
    list(clips.collect())
}

fn sections(text: &str) -> Vec<Section> {
    resource::parse(text).file().sections().collect()
}

/// The text with these animations in the resource `set`.
pub(super) fn write(source: &str, set: &str, mut clips: Vec<Clip>) -> Result<String, String> {
    let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
    let before = owner_section(source, "", set)?.property("animations").map(|value| value.syntax().text().to_string());
    // Godot saves them by name.
    clips.sort_by(|a, b| a.name.cmp(&b.name));
    let mut text = source.to_owned();
    let mut files: Vec<String> = Vec::new();
    let mut parts = String::new();
    let mut taken = sections(&text);
    for (index, frame) in clips.iter_mut().flat_map(|clip| &mut clip.frames).enumerate() {
        let (picture, part) = match &frame.texture {
            Texture::Kept(_) => continue,
            Texture::File(picture) => (picture, None),
            Texture::Part(picture, part) => (picture, Some(*part)),
        };
        let (declared, file, new) = external::declare(&text, &ExternalFile { kind: &picture.kind, uid: &picture.uid, path: &picture.path })?;
        if new {
            files.push(file.clone());
            text = declared;
            taken = sections(&text);
        }
        frame.texture = Texture::Kept(match part {
            None => format!("ExtResource(\"{file}\")"),
            Some([x, y, width, height]) => {
                let id = loop {
                    let id = library::new_id(&taken, "AtlasTexture", &format!("{set}/{index}/{}/{x}/{y}", parts.len()));
                    if !parts.contains(&format!("id=\"{id}\"")) {
                        break id;
                    }
                    parts.push(' ');
                };
                let place = [x, y, width, height].map(|value| (value as f32).to_string()).join(", ");
                parts += &format!("[sub_resource type=\"AtlasTexture\" id=\"{id}\"]{newline}atlas = ExtResource(\"{file}\"){newline}region = Rect2({place}){newline}{newline}");
                format!("SubResource(\"{id}\")")
            }
        });
    }
    let start = span(&owner_section(&text, "", set)?).start;
    text.insert_str(start, &parts);
    let lone = matches!(&clips[..], [clip] if *clip == Clip::new("default".into()));
    let after = (!lone).then(|| written(&clips, newline));
    let section = owner_section(&text, "", set)?;
    text = write_property(&text, &section, "animations", before.as_deref(), after.as_deref(), &["animations".into(), "script".into()])?;
    if let Some(before) = &before {
        text = external::drop_unused(text, before);
    }
    if let Some(after) = &after {
        text = in_order(text, "SubResource", after)?;
    }
    for file in &files {
        text = external::place_external(text, file)?;
    }
    if resource::parse(&text).has_errors() {
        return Err("Impossible de générer un fichier valide avec ces animations.".into());
    }
    Ok(text)
}

/// Puts the parts of images in the order of the frames, as Godot meets them,
/// each in a place that one of them had.
fn in_order(text: String, kind: &str, value: &str) -> Result<String, String> {
    let mut wanted: Vec<String> = Vec::new();
    for (_, id) in external::references(value).into_iter().filter(|(found, _)| *found == kind) {
        if !wanted.contains(&id) {
            wanted.push(id);
        }
    }
    let all = sections(&text);
    let ends = all.iter().skip(1).map(|section| span(section).start).chain([text.len()]);
    let mut places: Vec<(String, Range<usize>)> = Vec::new();
    for (section, end) in all.iter().zip(ends) {
        let range = span(section).start..end;
        // One that uses another stays after it.
        let id = section.field_str("id").filter(|_| section.name().as_deref() == Some("sub_resource") && !text[range.clone()].contains("SubResource("));
        if let Some(id) = id.filter(|id| wanted.contains(id)) {
            places.push((id, range));
        }
    }
    let mut blocks: Vec<(usize, &str)> =
        places.iter().map(|(id, range)| (wanted.iter().position(|other| other == id).unwrap_or(usize::MAX), &text[range.clone()])).collect();
    blocks.sort_by_key(|(rank, _)| *rank);
    let mut output = String::with_capacity(text.len());
    let mut last = 0;
    for ((_, range), (_, block)) in places.iter().zip(&blocks) {
        output += &text[last..range.start];
        output += block;
        last = range.end;
    }
    output += &text[last..];
    Ok(output)
}

/// The nodes that show the animation `old` of the resource `reference` follow its new name.
pub(super) fn rename_on_nodes(source: &str, reference: &str, old: &str, new: &str) -> Result<String, String> {
    let order = ["sprite_frames", "animation", "autoplay", "frame", "frame_progress", "speed_scale", "centered", "offset", "flip_h", "flip_v", "script"].map(str::to_owned);
    let mut text = source.to_owned();
    for index in 0..sections(source).len() {
        for (property, mark) in [("animation", "&"), ("autoplay", "")] {
            let section = sections(&text).swap_remove(index);
            let holds = section.name().as_deref() == Some("node") && section.property("sprite_frames").is_some_and(|value| value.syntax().text() == reference);
            let stored = section.property(property);
            let shown = stored.as_ref().and_then(Value::as_str).or_else(|| (property == "animation").then(|| "default".to_owned()));
            if !holds || shown.as_deref() != Some(old) {
                continue;
            }
            let before = stored.map(|value| value.syntax().text().to_string());
            let after = (property != "animation" || new != "default").then(|| format!("{mark}{}", quoted(new)));
            text = write_property(&text, &section, property, before.as_deref(), after.as_deref(), &order)?;
        }
    }
    Ok(text)
}

/// A texture that another scene can take: a file, or a part of one.
fn portable(text: &str, reference: &str) -> Option<Texture> {
    if reference == "null" {
        return Some(Texture::Kept(reference.to_owned()));
    }
    let (kind, id) = external::references(reference).pop()?;
    let picture = |id: &str| {
        let section = sections(text).into_iter().find(|section| section.name().as_deref() == Some("ext_resource") && section.field_str("id").as_deref() == Some(id))?;
        Some(Picture { kind: section.field_str("type")?, uid: section.field_str("uid").unwrap_or_default(), path: section.field_str("path")? })
    };
    if kind == "ExtResource" {
        return picture(&id).map(Texture::File);
    }
    let part = sub_resource(text, &id).ok()?;
    // A margin, or any other setting, would be lost.
    if part.field_str("type").as_deref() != Some("AtlasTexture") || part.properties().any(|entry| !matches!(entry.key().as_str(), "atlas" | "region")) {
        return None;
    }
    let region: Vec<f64> = part.property("region")?.items().iter().map(Value::as_float).collect::<Option<_>>()?;
    Some(Texture::Part(picture(&part.property("atlas")?.ext_resource_id()?)?, region.try_into().ok()?))
}

impl super::Document {
    fn frames_source(&self, file: &str) -> Result<String, String> {
        if file.is_empty() { Ok(self.text.clone()) } else { self.file_source(file) }
    }

    /// The animations of a `SpriteFrames` of the scene, or of its own `file`.
    pub(crate) fn sprite_frames(&self, file: &str, set: &str) -> Result<Vec<Clip>, String> {
        read(&self.frames_source(file)?, set)
    }

    /// The same frames for another scene. Those that only this one can hold are left out.
    pub(crate) fn portable_frames(&self, file: &str, frames: &[Frame]) -> Vec<Frame> {
        let Ok(text) = self.frames_source(file) else { return Vec::new() };
        let texture = |frame: &Frame| match &frame.texture {
            Texture::Kept(reference) => portable(&text, reference),
            other => Some(other.clone()),
        };
        frames.iter().filter_map(|frame| Some(Frame { texture: texture(frame)?, duration: frame.duration })).collect()
    }

    /// Writes the animations as one history entry. `renamed` is an animation
    /// that the nodes of the scene show under its former name.
    pub(crate) fn set_sprite_frames(
        &self,
        file: &str,
        set: &str,
        clips: Vec<Clip>,
        renamed: Option<&(String, String)>,
        selection: &[String],
    ) -> Result<Option<SceneChange>, String> {
        let source = self.frames_source(file)?;
        let text = write(&source, set, clips)?;
        let (mut scene, held) = if file.is_empty() { (text.clone(), None) } else { (self.text.clone(), Some(FileText { path: file.to_owned(), text: text.clone() })) };
        if let Some((old, new)) = renamed {
            let reference = if file.is_empty() {
                Some(format!("SubResource(\"{set}\")"))
            } else {
                let files = sections(&scene).into_iter().find(|section| section.name().as_deref() == Some("ext_resource") && section.field_str("path").as_deref() == Some(file));
                files.and_then(|section| section.field_str("id")).map(|id| format!("ExtResource(\"{id}\")"))
            };
            if let Some(reference) = reference {
                scene = rename_on_nodes(&scene, &reference, old, new)?;
            }
        }
        if text == source && scene == self.text {
            return Ok(None);
        }
        // The file must hold what it is read as.
        if !file.is_empty() {
            main_resource(&text)?;
        }
        Ok(Some(SceneChange { text: scene, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::SpriteFrames, file: held }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" uid=\"uid://hero\" path=\"res://hero.png\" id=\"1_hero\"]\n\n[sub_resource type=\"AtlasTexture\" id=\"AtlasTexture_a\"]\natlas = ExtResource(\"1_hero\")\nregion = Rect2(0, 0, 16, 16)\n\n[sub_resource type=\"SpriteFrames\" id=\"SpriteFrames_a\"]\nanimations = [{\n\"frames\": [{\n\"duration\": 1.0,\n\"texture\": SubResource(\"AtlasTexture_a\")\n}, {\n\"duration\": 0.3,\n\"texture\": null\n}],\n\"loop\": true,\n\"name\": &\"run\",\n\"speed\": 12.0\n}]\n\n[node name=\"Hero\" type=\"AnimatedSprite2D\" unique_id=1]\nsprite_frames = SubResource(\"SpriteFrames_a\")\nanimation = &\"run\"\nautoplay = \"run\"\n";

    fn picture(path: &str) -> Picture {
        Picture { kind: "Texture2D".into(), uid: String::new(), path: path.into() }
    }

    #[test]
    fn reads_and_writes_the_same_animations() {
        let clips = read(SCENE, "SpriteFrames_a").unwrap();
        assert_eq!((clips.len(), clips[0].name.as_str(), clips[0].speed, clips[0].looped, clips[0].frames.len()), (1, "run", 12., 1, 2));
        assert_eq!(write(SCENE, "SpriteFrames_a", clips).unwrap(), SCENE.replace("\"loop\": true", "\"loop\": 1"));
    }

    #[test]
    fn adds_parts_of_an_image_in_the_order_of_the_frames() {
        let mut clips = read(SCENE, "SpriteFrames_a").unwrap();
        let part = |x: f64| Frame { texture: Texture::Part(picture("res://hero.png"), [x, 0., 16., 16.]), duration: 1. };
        clips[0].frames.splice(0..0, [part(16.), part(32.)]);
        let mut idle = Clip::new("idle".into());
        idle.frames.push(Frame { texture: Texture::File(picture("res://idle.png")), duration: 1. / 3. });
        clips.push(idle);
        let text = write(SCENE, "SpriteFrames_a", clips).unwrap();
        let regions: Vec<&str> = text.match_indices("region = Rect2(").map(|(at, _)| &text[at + 15..at + 17]).collect();
        assert_eq!(regions, ["16", "32", "0,"], "{text}");
        assert_eq!(text.matches("path=\"res://hero.png\"").count(), 1, "the image is named once: {text}");
        assert!(text.find("res://idle.png") < text.find("res://hero.png"), "idle is met first: {text}");
        assert!(text.contains("\"duration\": 0.33333334,"), "{text}");
        assert!(text.find("&\"idle\"") < text.find("&\"run\"\n") || text.find("&\"idle\"") < text.find("&\"run\","), "{text}");
        // Without them, the file is as it was.
        let clips = read(SCENE, "SpriteFrames_a").unwrap();
        assert_eq!(write(&text, "SpriteFrames_a", clips).unwrap(), SCENE.replace("\"loop\": true", "\"loop\": 1"));
    }

    #[test]
    fn an_animation_that_goes_takes_its_images() {
        let text = write(SCENE, "SpriteFrames_a", vec![Clip::new("default".into())]).unwrap();
        assert!(!text.contains("AtlasTexture") && !text.contains("hero.png") && !text.contains("animations"), "{text}");
        assert!(text.contains("[sub_resource type=\"SpriteFrames\" id=\"SpriteFrames_a\"]\n\n[node"), "{text}");
        assert_eq!(read(&text, "SpriteFrames_a").unwrap(), [Clip::new("default".into())]);
    }

    #[test]
    fn the_nodes_follow_a_new_name() {
        let reference = "SubResource(\"SpriteFrames_a\")";
        let text = rename_on_nodes(SCENE, reference, "run", "cours \"vite\"").unwrap();
        assert!(text.contains("animation = &\"cours \\\"vite\\\"\"\nautoplay = \"cours \\\"vite\\\"\"\n"), "{text}");
        let plain = SCENE.replace("animation = &\"run\"\nautoplay = \"run\"\n", "");
        assert_eq!(rename_on_nodes(&plain, reference, "default", "idle").unwrap(), format!("{plain}animation = &\"idle\"\n"));
        assert_eq!(rename_on_nodes(&plain, reference, "run", "idle").unwrap(), plain);
        assert!(!rename_on_nodes(SCENE, reference, "run", "default").unwrap().contains("animation = &"));
    }

    #[test]
    fn frames_go_to_another_scene() {
        let part = portable(SCENE, "SubResource(\"AtlasTexture_a\")");
        assert_eq!(part, Some(Texture::Part(Picture { uid: "uid://hero".into(), ..picture("res://hero.png") }, [0., 0., 16., 16.])));
        assert_eq!(portable(&SCENE.replace("region =", "margin = Rect2(1, 1, 0, 0)\nregion ="), "SubResource(\"AtlasTexture_a\")"), None);
    }

    #[test]
    fn a_large_sheet_stays_quick() {
        let mut clips = read(SCENE, "SpriteFrames_a").unwrap();
        clips[0].frames.extend((0..1024).map(|index| Frame { texture: Texture::Part(picture("res://hero.png"), [f64::from(index % 32) * 16., f64::from(index / 32) * 16., 16., 16.]), duration: 1. }));
        let start = std::time::Instant::now();
        let text = write(SCENE, "SpriteFrames_a", clips).unwrap();
        assert_eq!(text.matches("type=\"AtlasTexture\"").count(), 1025);
        assert!(start.elapsed() < std::time::Duration::from_secs(2), "{:?}", start.elapsed());
    }
}
