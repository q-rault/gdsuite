//! The pictures of resources that Godot's preview renders, as Godot's
//! editor shows them: in the inspector, next to a material, a mesh or a
//! texture, and in Fichiers, next to such a file.

use crate::Workbench;
use gpui::{Image, ImageFormat};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The start of the key of a mesh in a GridMap's palette.
pub const ITEM: &str = "item:";

/// The files Fichiers shows a picture for, when Godot can draw them.
const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "svg", "bmp", "tga", "tres", "res", "material", "mesh"];

#[derive(Default)]
struct Entry {
    picture: Option<Arc<Image>>,
    /// The picture shows the resource as it is now.
    fresh: bool,
    pending: bool,
    /// The decoded PNG, for the tests.
    png: Vec<u8>,
}

#[derive(Default)]
pub struct Previews {
    entries: HashMap<String, Entry>,
}

impl Previews {
    /// Whether to ask Godot for this picture now.
    fn wants(&mut self, key: &str) -> bool {
        let entry = self.entries.entry(key.to_owned()).or_default();
        if entry.fresh || entry.pending {
            return false;
        }
        entry.pending = true;
        true
    }

    /// Godot's answer: a PNG, or nothing to show.
    pub fn received(&mut self, key: &str, png: Option<&str>) {
        let entry = self.entries.entry(key.to_owned()).or_default();
        entry.pending = false;
        entry.fresh = true;
        match png.and_then(decode_base64) {
            Some(bytes) => {
                entry.picture = Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone())));
                entry.png = bytes;
            }
            None => {
                entry.picture = None;
                entry.png.clear();
            }
        }
    }

    /// Godot stopped before it answered.
    pub fn ask_again(&mut self) {
        self.entries.values_mut().for_each(|entry| entry.pending = false);
    }

    /// The pictures may be out of date: they are asked again, and the old
    /// ones stay until the new ones come.
    /// The meshes of a GridMap's palette do not change with the scene.
    pub fn refresh(&mut self) {
        for (_, entry) in self.entries.iter_mut().filter(|(key, _)| !key.starts_with(ITEM)) {
            entry.fresh = false;
        }
    }

    /// The pictures of a palette are asked again when it opens.
    pub fn forget_items(&mut self) {
        self.entries.retain(|key, _| !key.starts_with(ITEM));
    }

    pub fn picture(&self, key: &str) -> Option<Arc<Image>> {
        self.entries.get(key).and_then(|entry| entry.picture.clone())
    }

    /// The PNG of a picture, once Godot sent it.
    pub fn png(&self, key: &str) -> Option<&[u8]> {
        self.entries.get(key).map(|entry| entry.png.as_slice()).filter(|png| !png.is_empty())
    }

    /// Whether Godot still draws some, for the tests.
    pub fn waiting(&self) -> bool {
        self.entries.values().any(|entry| entry.pending)
    }

    pub fn is_fresh(&self, key: &str) -> bool {
        self.entries.get(key).is_some_and(|entry| entry.fresh)
    }
}

/// The key of a node's resource property, named as the inspector names it.
pub fn node_key(node: &str, property: &str) -> String {
    format!("node:{node}|{property}")
}

/// The key of a file of the project.
pub fn file_key(resource: &str) -> String {
    format!("file:{resource}")
}

/// Whether Fichiers may show a picture for this file.
pub fn shows_picture(name: &str) -> bool {
    Path::new(name).extension().and_then(|ext| ext.to_str()).is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

pub(crate) fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let text = text.trim_end_matches('=').as_bytes();
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0);
    for &c in text {
        buffer = (buffer << 6) | u32::from(value(c)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    Some(bytes)
}

impl Workbench {
    /// Asks Godot for the pictures the inspector and Fichiers show now.
    pub(crate) fn request_previews(&mut self) {
        let mut wanted: Vec<(String, serde_json::Value)> = self.cells.pictures().collect();
        if let Some(node) = self.properties.path.clone() {
            let mut stack: Vec<&crate::properties::NodeProperty> = self.properties.groups.iter().flat_map(|group| group.properties.iter()).collect();
            while let Some(property) = stack.pop() {
                stack.extend(property.children.iter());
                if property.kind == "resource" && property.display() != "Vide" {
                    let key = node_key(&node, &property.name);
                    wanted.push((key, serde_json::json!({"node": node, "property": property.name})));
                }
            }
        }
        for name in self.files.entry_names() {
            if shows_picture(&name) {
                let resource = self.files.resource_path(&name);
                wanted.push((file_key(&resource), serde_json::json!({"file": resource})));
            }
        }
        for (key, mut payload) in wanted {
            if self.previews.wants(&key) {
                payload["key"] = key.into();
                self.send(&format!("resource_preview {payload}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_godot_base64() {
        assert_eq!(decode_base64("iVBORw0KGgo=").unwrap(), b"\x89PNG\r\n\x1a\n");
        assert_eq!(decode_base64("TWFu").unwrap(), b"Man");
        assert_eq!(decode_base64("TWE=").unwrap(), b"Ma");
        assert!(decode_base64("T#E=").is_none());
    }

    #[test]
    fn asks_once_until_out_of_date() {
        let mut previews = Previews::default();
        assert!(previews.wants("file:res://a.png"));
        assert!(!previews.wants("file:res://a.png"), "already asked");
        previews.received("file:res://a.png", Some("TWFu"));
        assert!(!previews.wants("file:res://a.png") && previews.is_fresh("file:res://a.png"));
        previews.refresh();
        assert!(previews.picture("file:res://a.png").is_some(), "the old picture stays");
        assert!(previews.wants("file:res://a.png"));
        assert!(shows_picture("tiles_albedo.WEBP") && shows_picture("floor.tres") && !shows_picture("stage.tscn"));
    }
}
