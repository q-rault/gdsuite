//! The TileSet panel: the sources, tiles, terrains, collisions and layers of
//! the selected TileMapLayer's TileSet. Godot makes each change on a copy and
//! answers the lines to write, so that ⌘Z and the file stay the host's.

mod panel;
mod views;

use crate::messages::{Flow, payload};
use crate::previews::decode_base64;
use crate::{Workbench, layout::Panel};
use gpui::{Bounds, Context, Image, ImageFormat, Pixels};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// A tile of an atlas and one of its versions: 0 for the tile itself.
pub(crate) type Version = [i64; 3];
/// The center of a tile, among its terrain bits.
const CENTER: i64 = -1;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum View {
    #[default]
    Tiles,
    Terrains,
    Collisions,
    Layers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Number {
    TextureOrigin(usize),
    ZIndex,
    YSortOrigin,
    Probability,
    Frames,
    Columns,
    Speed,
    Duration,
    FrameSeparation(usize),
}

/// What is typed in the TileSet panel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Field {
    CellSize(usize),
    Region(usize),
    Margins(usize),
    Separation(usize),
    Tile(Number),
    Modulate,
    CustomData(usize),
    /// The layers as numbers: 1, 3.
    CollisionLayer(usize),
    CollisionMask(usize),
    CustomName(usize),
    TerrainName(usize, usize),
    TerrainColor(usize, usize),
}

impl Field {
    /// Whether it takes any text, not only a calculation.
    pub(crate) fn text(self) -> bool {
        !matches!(self, Self::CellSize(_) | Self::Region(_) | Self::Margins(_) | Self::Separation(_) | Self::Tile(_))
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct Physics {
    layer: u32,
    mask: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct TerrainSet {
    /// Corners and sides, corners, or sides.
    mode: i64,
    terrains: Vec<crate::cells::Terrain>,
    /// The bits a tile has here, with their place from its center, in tiles.
    bits: Vec<(i64, f32, f32)>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Custom {
    name: String,
    #[serde(rename = "type")]
    kind: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Set {
    shape: i64,
    size: [i64; 2],
    /// The shape of a cell from its center, in pixels.
    outline: Vec<[f32; 2]>,
    physics: Vec<Physics>,
    terrain_sets: Vec<TerrainSet>,
    custom_data: Vec<Custom>,
    occlusion: i64,
    navigation: i64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Polygon {
    points: Vec<[f32; 2]>,
    one_way: bool,
}

/// One version of a tile, with what Godot's TileData holds.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Data {
    id: i64,
    terrain_set: i64,
    terrain: i64,
    /// The terrain of each bit that has one, by its number.
    bits: HashMap<String, i64>,
    polygons: Vec<Vec<Polygon>>,
    custom_data: Vec<String>,
    flip_h: bool,
    flip_v: bool,
    transpose: bool,
    texture_origin: [i64; 2],
    modulate: String,
    z_index: i64,
    y_sort_origin: i64,
    probability: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Animation {
    frames: i64,
    columns: i64,
    separation: [i64; 2],
    speed: f64,
    mode: i64,
    duration: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Tile {
    at: [i64; 2],
    size: [i64; 2],
    versions: Vec<Data>,
    animation: Animation,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Atlas {
    /// The size of a tile in the image, in pixels.
    region: [i64; 2],
    margins: [i64; 2],
    separation: [i64; 2],
    /// How many tiles the image has room for.
    grid: [i64; 2],
    /// Whether some tiles are outside the image.
    outside: bool,
    tiles: Vec<Tile>,
}

impl Atlas {
    /// The pixels of the cells from `at`, in the image.
    fn area(&self, at: [i64; 2], size: [i64; 2]) -> [f32; 4] {
        let along = |axis: usize| {
            let step = self.region[axis] + self.separation[axis];
            ((self.margins[axis] + at[axis] * step) as f32, (size[axis] * step - self.separation[axis]) as f32)
        };
        let ((x, width), (y, height)) = (along(0), along(1));
        [x, y, width, height]
    }

    /// The cell of the image under a pixel, even without a tile.
    fn cell(&self, x: f32, y: f32) -> Option<[i64; 2]> {
        let along = |axis: usize, value: f32| {
            let step = (self.region[axis] + self.separation[axis]).max(1) as f32;
            let cell = ((value - self.margins[axis] as f32) / step).floor() as i64;
            (cell >= 0 && cell < self.grid[axis]).then_some(cell)
        };
        Some([along(0, x)?, along(1, y)?])
    }

    fn tile_at(&self, cell: [i64; 2]) -> Option<&Tile> {
        self.tiles.iter().find(|tile| (0..2).all(|axis| cell[axis] >= tile.at[axis] && cell[axis] < tile.at[axis] + tile.size[axis]))
    }

    fn data(&self, [x, y, version]: Version) -> Option<(&Tile, &Data)> {
        let tile = self.tiles.iter().find(|tile| tile.at == [x, y])?;
        Some((tile, tile.versions.iter().find(|data| data.id == version)?))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Source {
    id: i64,
    name: String,
    /// The key of its image.
    picture: String,
    atlas: Option<Atlas>,
    scenes: Vec<crate::cells::Named>,
}

#[derive(Debug, Deserialize)]
struct Picture {
    size: [f32; 2],
    png: String,
}

/// What Godot tells of a layer's TileSet.
#[derive(Debug, Deserialize)]
pub(crate) struct Shown {
    path: String,
    signature: String,
    present: bool,
    readonly: String,
    set: Option<Set>,
    sources: Vec<Source>,
    pictures: HashMap<String, Picture>,
}

/// What the pointer does in the atlas or in the collision editor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Drag {
    /// From a cell to another: tiles to choose, or to create where there is none.
    Cells { from: [i64; 2], to: [i64; 2], create: bool, merged: bool, add: bool },
    /// The terrain bits met: a tile, its version and the bit.
    Terrain { bits: Vec<[i64; 4]>, erase: bool },
    /// A point of the shown polygon.
    Point(usize),
}

#[derive(Default)]
pub(crate) struct TileSets {
    /// Whether Godot has yet to describe the TileSet.
    pub(crate) awaited: bool,
    /// The node whose TileSet shows.
    path: Option<String>,
    signature: String,
    present: bool,
    readonly: String,
    set: Option<Set>,
    sources: Vec<Source>,
    pictures: HashMap<String, (Arc<Image>, [f32; 2])>,
    /// The scene changed: Godot is asked again.
    pub(crate) stale: bool,
    pub(crate) asked: Option<String>,
    /// The changes to come, one at a time.
    queue: VecDeque<Value>,
    pub(crate) pending: Option<u64>,
    view: View,
    /// The shown source, by its number in the TileSet.
    source: Option<i64>,
    chosen: Vec<Version>,
    /// The terrain to paint: a set and a number.
    terrain: (usize, usize),
    erasing: bool,
    layer: usize,
    polygon: usize,
    /// The points of the shown polygon while they change, before Godot has them.
    draft: Option<Vec<[f32; 2]>>,
    drag: Option<Drag>,
    /// Where the pointer was last, in the atlas.
    pointer: gpui::Point<Pixels>,
    /// The terrain bits painted before Godot has them.
    painted: HashMap<[i64; 4], Option<usize>>,
    /// A tile to choose once Godot made it.
    wanted: Option<Version>,
    /// Points for a pixel of the image, or none to fit it.
    zoom: Option<f32>,
    /// Where the atlas and the collision editor are drawn.
    atlas: Bounds<Pixels>,
    shape: Bounds<Pixels>,
    /// A click in the panel: Delete then means its tiles.
    pub(crate) active: bool,
}

impl TileSets {
    fn shown(&self) -> Option<&Source> {
        self.sources.iter().find(|source| Some(source.id) == self.source)
    }

    fn atlas(&self) -> Option<&Atlas> {
        self.shown()?.atlas.as_ref()
    }

    fn editable(&self) -> bool {
        self.set.is_some() && self.readonly.is_empty()
    }

    /// The version of a tile that the views show and change.
    fn version(&self, [x, y]: [i64; 2]) -> i64 {
        self.chosen.iter().find(|tile| tile[..2] == [x, y]).map_or(0, |tile| tile[2])
    }

    /// The first chosen tile, whose values the fields show.
    fn first(&self) -> Option<(&Tile, &Data)> {
        self.atlas()?.data(*self.chosen.first()?)
    }

    /// The polygons of the first chosen tile on the shown physics layer.
    fn polygons(&self) -> &[Polygon] {
        self.first().and_then(|(_, data)| data.polygons.get(self.layer)).map(Vec::as_slice).unwrap_or_default()
    }

    fn receive(&mut self, shown: Shown) {
        let Shown { path, signature, present, readonly, set, sources, pictures } = shown;
        for (key, picture) in pictures {
            if let Some(bytes) = decode_base64(&picture.png).filter(|bytes| !bytes.is_empty()) {
                self.pictures.insert(key, (Arc::new(Image::from_bytes(ImageFormat::Png, bytes)), picture.size));
            }
        }
        if self.path.as_ref() != Some(&path) {
            self.chosen.clear();
            self.queue.clear();
            self.zoom = None;
        }
        (self.path, self.signature, self.present, self.readonly, self.set, self.sources) = (Some(path), signature, present, readonly, set, sources);
        self.pictures.retain(|key, _| self.sources.iter().any(|source| &source.picture == key));
        if self.shown().is_none() {
            self.source = self.sources.first().map(|source| source.id);
            self.chosen.clear();
        }
        if let Some(tile) = self.wanted.filter(|tile| self.atlas().is_some_and(|atlas| atlas.data(*tile).is_some())) {
            self.chosen = vec![tile];
            self.wanted = None;
        }
        let mut chosen = std::mem::take(&mut self.chosen);
        chosen.retain(|tile| self.atlas().is_some_and(|atlas| atlas.data(*tile).is_some()));
        self.chosen = chosen;
        if let Some(set) = &self.set {
            self.layer = self.layer.min(set.physics.len().saturating_sub(1));
            self.terrain.0 = self.terrain.0.min(set.terrain_sets.len().saturating_sub(1));
            let count = set.terrain_sets.get(self.terrain.0).map_or(0, |group| group.terrains.len());
            self.terrain.1 = self.terrain.1.min(count.saturating_sub(1));
        }
        self.polygon = self.polygon.min(self.polygons().len());
        if self.queue.is_empty() && self.pending.is_none() && self.drag.is_none() {
            // A polygon still open has no change of its own yet.
            if self.draft.as_ref().is_some_and(|points| self.polygons().get(self.polygon).is_some_and(|polygon| &polygon.points == points)) {
                self.draft = None;
            }
            self.painted.clear();
        }
    }

    /// The terrain bit of a tile nearest to a pixel of the image.
    fn bit_at(&self, x: f32, y: f32) -> Option<[i64; 4]> {
        let (atlas, set) = (self.atlas()?, self.set.as_ref()?);
        let tile = atlas.tile_at(atlas.cell(x, y)?)?;
        let group = set.terrain_sets.get(self.terrain.0)?;
        let [left, top, width, height] = atlas.area(tile.at, tile.size);
        let at = [(x - left - width / 2.) / set.size[0].max(1) as f32, (y - top - height / 2.) / set.size[1].max(1) as f32];
        let away = |place: &(i64, f32, f32)| (place.1 - at[0]).hypot(place.2 - at[1]);
        let nearest = std::iter::once((CENTER, 0., 0.)).chain(group.bits.iter().copied()).min_by(|a, b| away(a).total_cmp(&away(b)))?;
        Some([tile.at[0], tile.at[1], self.version(tile.at), nearest.0])
    }

    /// The polygons once the shown one has these points: none removes it.
    fn with_points(&self, points: Vec<[f32; 2]>) -> Vec<Value> {
        let mut polygons = self.polygons().to_vec();
        match polygons.get_mut(self.polygon) {
            Some(_) if points.is_empty() => drop(polygons.remove(self.polygon)),
            Some(polygon) => polygon.points = points,
            None if points.is_empty() => {}
            None => polygons.push(Polygon { points, one_way: false }),
        }
        polygons.iter().map(|polygon| json!({ "points": polygon.points, "one_way": polygon.one_way })).collect()
    }
}

/// The numbers of the bits that are on: 1, 3.
fn layers_text(bits: u32) -> String {
    let on: Vec<String> = (0..32).filter(|bit| bits & (1 << bit) != 0).map(|bit| (bit + 1).to_string()).collect();
    if on.is_empty() { "aucune".into() } else { on.join(", ") }
}

fn layers_bits(text: &str) -> Option<u32> {
    if text.trim().is_empty() || text.trim() == "aucune" {
        return Some(0);
    }
    text.split([',', ' ']).filter(|part| !part.is_empty()).try_fold(0, |bits, part| match part.parse::<u32>() {
        Ok(layer @ 1..=32) => Some(bits | (1 << (layer - 1))),
        _ => None,
    })
}

/// `#RRGGBB` or `#RRGGBBAA`, as Godot reads it.
fn color_text(text: &str) -> Option<String> {
    let digits = text.trim().trim_start_matches('#');
    (matches!(digits.len(), 6 | 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())).then(|| digits.to_lowercase())
}

/// The distance from a point to a side of a polygon.
fn away([x, y]: [f32; 2], [ax, ay]: [f32; 2], [bx, by]: [f32; 2]) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
    (x - ax - along * dx).hypot(y - ay - along * dy)
}

impl Workbench {
    /// Follows the selected layer while the panel shows, and sends the next change.
    pub(crate) fn follow_tile_set(&mut self) {
        if !self.panel_shown(Panel::TileSet) || self.busy() {
            return;
        }
        let layer = self.tile_layer();
        let sets = &mut self.tile_sets;
        let Some(path) = layer else {
            if sets.path.take().is_some() {
                *sets = TileSets { view: sets.view, ..Default::default() };
            }
            sets.asked = None;
            return;
        };
        if sets.asked.as_ref() != Some(&path) || std::mem::take(&mut sets.stale) {
            // What is known of another node says nothing of this one.
            let signature = if sets.path.as_ref() == Some(&path) { sets.signature.as_str() } else { "" };
            let request = json!({ "path": path, "signature": signature, "pictures": sets.pictures.keys().collect::<Vec<_>>() });
            sets.asked = Some(path);
            sets.stale = false;
            sets.awaited = true;
            self.send(&format!("tile_set {request}"));
            return;
        }
        if sets.pending.is_none()
            && let Some(change) = sets.queue.pop_front()
        {
            let request = self.properties.next_request();
            self.tile_sets.pending = Some(request);
            self.send(&format!("tile_set_edit {}", json!({ "request": request, "path": path, "change": change })));
        }
    }

    /// The selected TileMapLayer.
    pub(crate) fn tile_layer(&self) -> Option<String> {
        let [path] = self.selected_paths.as_slice() else { return None };
        self.nodes.iter().any(|row| &row.path == path && row.class == "TileMapLayer").then(|| path.clone())
    }

    pub(crate) fn on_tile_set(&mut self, message: Shown, cx: &mut Context<Self>) -> Flow {
        if self.tile_sets.asked.as_ref() == Some(&message.path) {
            self.tile_sets.awaited = false;
            self.tile_sets.receive(message);
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_tile_set_edit(&mut self, message: payload::TileSetEdit, cx: &mut Context<Self>) -> Flow {
        let payload::TileSetEdit { request, error, file, set, steps } = message;
        if self.tile_sets.pending != Some(request) {
            return Flow::Break(None);
        }
        self.tile_sets.pending = None;
        let result = match error {
            Some(error) => Err(error),
            None => self.document.edit_tile_set(&file, &set, &steps, &self.selected_paths).and_then(|change| match change {
                Some(change) => self.stage_edit(change),
                None => {
                    self.forget_tile_changes();
                    Ok(())
                }
            }),
        };
        if let Err(error) = result {
            // The next changes were made for a TileSet that had this one.
            self.forget_tile_changes();
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    /// What was drawn ahead of Godot goes, with the changes that wait.
    pub(crate) fn forget_tile_changes(&mut self) {
        let sets = &mut self.tile_sets;
        sets.queue.clear();
        sets.painted.clear();
        (sets.draft, sets.wanted) = (None, None);
    }

    /// Asks for a change of the shown TileSet.
    fn change_tile_set(&mut self, change: Value) {
        if self.tile_sets.editable() {
            self.tile_sets.queue.push_back(change);
        } else {
            self.status = self.tile_sets.readonly.clone();
        }
    }

    /// A change of the chosen tiles.
    fn change_tiles(&mut self, op: &str, mut change: Value) {
        let (Some(source), false) = (self.tile_sets.source, self.tile_sets.chosen.is_empty()) else {
            self.status = "Choisissez d’abord une tuile.".into();
            return;
        };
        change["op"] = op.into();
        change["source"] = source.into();
        if change["tiles"].is_null() {
            change["tiles"] = json!(self.tile_sets.chosen);
        }
        self.change_tile_set(change);
    }

    /// Whether Delete means the chosen tiles.
    pub(crate) fn delete_tiles(&mut self) -> bool {
        if !self.tile_sets.active || !self.panel_shown(Panel::TileSet) {
            return false;
        }
        if self.tile_sets.view == View::Tiles && !self.tile_sets.chosen.is_empty() {
            self.change_tiles("tile_remove", json!({}));
        }
        true
    }

    /// Adds an image as a source, or a scene to a collection of scenes.
    fn add_tile_source(&mut self, file: &str) {
        let scenes = self.tile_sets.shown().filter(|source| source.atlas.is_none()).map(|source| source.id);
        let source = scenes.or_else(|| self.tile_sets.sources.iter().find(|source| source.atlas.is_none()).map(|source| source.id));
        self.change_tile_set(json!({ "op": "source_add", "file": file, "source": source.unwrap_or(-1) }));
    }

    pub(crate) fn finish_tile_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        let number = || crate::numbers::evaluate(text).ok_or("Entrez une valeur numérique valide.".to_owned());
        let sets = &self.tile_sets;
        let set = sets.set.as_ref().ok_or("Ce nœud n’a plus de TileSet.")?;
        let source = sets.source.unwrap_or(-1);
        let pair = |mut value: [i64; 2], axis: usize| {
            value[axis] = number()? as i64;
            Ok::<_, String>(json!(value))
        };
        let on_set = |property: String, value: Value| json!({ "op": "set", "property": property, "value": value });
        let atlas = || sets.atlas().ok_or("Cette source n’a pas d’image.".to_owned());
        let on_source = |property: &str, value: Value| json!({ "op": "source_set", "source": source, "property": property, "value": value });
        let bits = || layers_bits(text).ok_or("Écrivez des numéros de 1 à 32, comme 1, 3.".to_owned());
        let color = || color_text(text).ok_or("Écrivez une couleur comme #FF8800.".to_owned());
        let change = match field {
            Field::CellSize(axis) => on_set("tile_size".into(), pair(set.size, axis)?),
            Field::Region(axis) => on_source("texture_region_size", pair(atlas()?.region, axis)?),
            Field::Margins(axis) => on_source("margins", pair(atlas()?.margins, axis)?),
            Field::Separation(axis) => on_source("separation", pair(atlas()?.separation, axis)?),
            Field::CollisionLayer(index) => on_set(format!("physics_layer_{index}/collision_layer"), bits()?.into()),
            Field::CollisionMask(index) => on_set(format!("physics_layer_{index}/collision_mask"), bits()?.into()),
            Field::CustomName(index) => on_set(format!("custom_data_layer_{index}/name"), text.trim().into()),
            Field::TerrainName(group, index) => on_set(format!("terrain_set_{group}/terrain_{index}/name"), text.trim().into()),
            Field::TerrainColor(group, index) => on_set(format!("terrain_set_{group}/terrain_{index}/color"), color()?.into()),
            Field::Modulate => {
                let value = color()?;
                self.change_tiles("tile_set", json!({ "property": "modulate", "value": value }));
                return Ok(());
            }
            Field::CustomData(index) => {
                self.change_tiles("custom_data", json!({ "index": index, "value": text }));
                return Ok(());
            }
            Field::Tile(kind) => {
                let (tile, data) = sets.first().ok_or("Choisissez d’abord une tuile.")?;
                let (op, property, value) = match kind {
                    Number::TextureOrigin(axis) => ("tile_set", "texture_origin", pair(data.texture_origin, axis)?),
                    Number::ZIndex => ("tile_set", "z_index", number()?.into()),
                    Number::YSortOrigin => ("tile_set", "y_sort_origin", number()?.into()),
                    Number::Probability => ("tile_set", "probability", number()?.into()),
                    Number::Frames => ("animation", "frames", number()?.into()),
                    Number::Columns => ("animation", "columns", number()?.into()),
                    Number::Speed => ("animation", "speed", number()?.into()),
                    Number::Duration => ("animation", "duration", number()?.into()),
                    Number::FrameSeparation(axis) => ("animation", "separation", pair(tile.animation.separation, axis)?),
                };
                self.change_tiles(op, json!({ "property": property, "value": value }));
                return Ok(());
            }
        };
        self.change_tile_set(change);
        Ok(())
    }

    /// Whether every change reached the scene and came back, for the tests.
    pub(crate) fn tile_set_settled(&self) -> bool {
        let sets = &self.tile_sets;
        sets.queue.is_empty() && sets.pending.is_none() && !sets.stale && !sets.awaited && sets.path.is_some() && sets.path == sets.asked && !self.busy()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(id: i64) -> Data {
        serde_json::from_value(json!({
            "id": id, "terrain_set": -1, "terrain": -1, "bits": {}, "polygons": [[]], "custom_data": [], "flip_h": false, "flip_v": false,
            "transpose": false, "texture_origin": [0, 0], "modulate": "ffffffff", "z_index": 0, "y_sort_origin": 0, "probability": 1.0
        }))
        .unwrap()
    }

    fn sets() -> TileSets {
        let animation = Animation { frames: 1, columns: 0, separation: [0, 0], speed: 1., mode: 0, duration: 1. };
        let tile = |at: [i64; 2], size: [i64; 2]| Tile { at, size, versions: vec![data(0), data(2)], animation: animation.clone() };
        let atlas = Atlas {
            region: [16, 16],
            margins: [1, 1],
            separation: [2, 0],
            grid: [4, 3],
            outside: false,
            tiles: vec![tile([0, 0], [1, 1]), tile([1, 0], [2, 2])],
        };
        let set = json!({ "shape": 0, "size": [16, 16], "outline": [], "physics": [{ "layer": 1, "mask": 1 }], "custom_data": [], "occlusion": 0, "navigation": 0,
            "terrain_sets": [{ "mode": 2, "terrains": [{ "name": "Herbe", "color": "00ff00" }], "bits": [[0, 0.333, 0.0], [4, 0.0, 0.333], [8, -0.333, 0.0], [12, 0.0, -0.333]] }] });
        TileSets {
            set: serde_json::from_value(set).unwrap(),
            sources: vec![Source { id: 3, name: "tuiles".into(), picture: "k".into(), atlas: Some(atlas), scenes: vec![] }],
            source: Some(3),
            ..Default::default()
        }
    }

    #[test]
    fn finds_cells_and_large_tiles_in_an_image_with_margins() {
        let sets = sets();
        let atlas = sets.atlas().unwrap();
        assert_eq!(atlas.area([1, 0], [2, 2]), [19., 1., 34., 32.]);
        assert_eq!((atlas.cell(0.5, 5.), atlas.cell(20., 5.), atlas.cell(200., 5.)), (None, Some([1, 0]), None));
        assert_eq!(atlas.tile_at([2, 1]).map(|tile| tile.at), Some([1, 0]));
        assert!(atlas.tile_at([3, 0]).is_none());
    }

    #[test]
    fn a_click_on_a_tile_means_its_nearest_terrain_bit() {
        let mut sets = sets();
        assert_eq!(sets.bit_at(9., 9.), Some([0, 0, 0, CENTER]));
        assert_eq!(sets.bit_at(16., 9.), Some([0, 0, 0, 0]), "the right side");
        sets.chosen = vec![[0, 0, 2]];
        assert_eq!(sets.bit_at(9., 2.), Some([0, 0, 2, 12]), "the top of the chosen version");
        assert_eq!(sets.bit_at(60., 5.), None, "no tile");
    }

    #[test]
    fn changes_one_polygon_among_others() {
        let mut sets = sets();
        sets.chosen = vec![[0, 0, 0]];
        let square = vec![[0., 0.], [4., 0.], [4., 4.]];
        assert_eq!(sets.with_points(square.clone()).len(), 1, "a new one");
        let source = &mut sets.sources[0];
        source.atlas.as_mut().unwrap().tiles[0].versions[0].polygons[0] =
            vec![Polygon { points: square.clone(), one_way: true }, Polygon { points: square, one_way: false }];
        let changed = sets.with_points(vec![[1., 1.], [2., 1.], [2., 2.]]);
        assert_eq!((changed.len(), changed[0]["one_way"].clone(), changed[0]["points"][0].clone()), (2, json!(true), json!([1.0, 1.0])));
        assert_eq!(sets.with_points(vec![]).len(), 1);
    }

    #[test]
    fn reads_layers_and_colors() {
        assert_eq!((layers_text(0b101), layers_text(0)), ("1, 3".into(), "aucune".into()));
        assert_eq!((layers_bits("1, 3"), layers_bits(""), layers_bits("33"), layers_bits("a")), (Some(0b101), Some(0), None, None));
        assert_eq!((color_text("#FF8800"), color_text("12")), (Some("ff8800".into()), None));
        assert!(away([5., 1.], [0., 0.], [10., 0.]) < 1.01);
    }
}
