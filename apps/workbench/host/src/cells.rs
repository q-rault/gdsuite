//! The palette that paints the cells of a `TileMapLayer` or a `GridMap`, over
//! the view. Godot paints the live node and answers each stroke with its cells
//! before and after: the scene is written without loading it again.

use crate::messages::{Flow, payload};
use crate::previews::decode_base64;
use crate::{Workbench, icons, theme};
use gpui::{
    Bounds, Context, Div, Image, ImageFormat, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, canvas, div, outline, point, prelude::*,
    px, rgb, rgba, size,
};
use serde::Deserialize;
use std::sync::Arc;

/// The width a tile of the palette aims for, in points.
const TILE: f32 = 32.;
const PALETTE_HEIGHT: f32 = 148.;
/// How a tile lies, as Godot keeps it in the alternative's number.
const FLIP_H: i64 = 4096;
const FLIP_V: i64 = 8192;
const TRANSPOSE: i64 = 16384;
const FLAGS: i64 = FLIP_H | FLIP_V | TRANSPOSE;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Tool {
    #[default]
    Paint,
    Rect,
    Fill,
    Pick,
}

impl Tool {
    /// Its name for the preview, Godot's icon, its label and Godot's key.
    const ALL: [(Self, &'static str, &'static str, &'static str, &'static str); 4] = [
        (Self::Paint, "paint", icons::PAINT, "Peindre", "d"),
        (Self::Rect, "rect", icons::RECTANGLE, "Rectangle", "r"),
        (Self::Fill, "fill", icons::BUCKET, "Remplir", "b"),
        (Self::Pick, "pick", icons::PICKER, "Pipette", "p"),
    ];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|tool| tool.0 == self).expect("every tool").1
    }
}

/// How the tiles of the brush are turned and mirrored: a 2 × 2 matrix, by rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Turn([i64; 4]);

impl Default for Turn {
    fn default() -> Self {
        Self([1, 0, 0, 1])
    }
}

impl Turn {
    const RIGHT: Self = Self([0, -1, 1, 0]);
    const LEFT: Self = Self([0, 1, -1, 0]);
    const MIRROR_X: Self = Self([-1, 0, 0, 1]);
    const MIRROR_Y: Self = Self([1, 0, 0, -1]);

    fn then(self, next: Self) -> Self {
        let ([a, b, c, d], [e, f, g, h]) = (self.0, next.0);
        Self([e * a + f * c, e * b + f * d, g * a + h * c, g * b + h * d])
    }

    /// Godot transposes a tile first, then mirrors it.
    fn flags(self) -> i64 {
        let [a, b, c, d] = self.0;
        (if a + b < 0 { FLIP_H } else { 0 }) | (if c + d < 0 { FLIP_V } else { 0 }) | (if a == 0 { TRANSPOSE } else { 0 })
    }

    fn from_flags(flags: i64) -> Self {
        let turn = if flags & TRANSPOSE != 0 { Self([0, 1, 1, 0]) } else { Self::default() };
        let turn = if flags & FLIP_H != 0 { turn.then(Self::MIRROR_X) } else { turn };
        if flags & FLIP_V != 0 { turn.then(Self::MIRROR_Y) } else { turn }
    }

    fn apply(self, [x, y]: [i64; 2]) -> [i64; 2] {
        let [a, b, c, d] = self.0;
        [a * x + b * y, c * x + d * y]
    }
}

/// A tile of the palette: its source, its place in the atlas, its alternative.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Tile {
    source: i64,
    at: [i64; 2],
    alternative: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct AtlasTile {
    at: [i64; 2],
    /// Its pixels in the texture: x, y, width, height.
    region: [f32; 4],
    alternatives: Vec<i64>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Named {
    pub(crate) id: i64,
    pub(crate) name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Source {
    id: i64,
    name: String,
    size: [f32; 2],
    /// The width of a tile, in pixels.
    tile: f32,
    tiles: Vec<AtlasTile>,
    scenes: Vec<Named>,
    png: String,
    #[serde(skip)]
    picture: Option<Arc<Image>>,
}

/// A terrain of a TileSet: its tiles join by themselves.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Terrain {
    pub(crate) name: String,
    /// `rrggbb`.
    pub(crate) color: String,
}

#[derive(Default)]
pub(crate) struct Cells {
    /// The node being painted, or none while the pointer selects.
    pub(crate) path: Option<String>,
    library: String,
    signature: String,
    /// The terrains of each set, and the one to paint instead of the tiles.
    terrains: Vec<Vec<Terrain>>,
    terrain: Option<[usize; 2]>,
    /// Whether the terrains show in place of the tiles.
    joining: bool,
    /// Whether a terrain joins only the cells of its stroke.
    along: bool,
    sources: Vec<Source>,
    items: Vec<Named>,
    /// Which source shows, by its place in the list.
    source: usize,
    tool: Tool,
    erasing: bool,
    tiles: Vec<Tile>,
    turn: Turn,
    item: Option<i64>,
    floor: i64,
    /// Where the atlas is drawn, and the tile a selection started from.
    atlas: Bounds<Pixels>,
    selecting: Option<[i64; 2]>,
}

impl Cells {
    /// The brush for the preview: each tile with its place in the pattern.
    fn brush(&self) -> serde_json::Value {
        let places: Vec<[i64; 2]> = self.tiles.iter().map(|tile| self.turn.apply(tile.at)).collect();
        let low = |axis: usize| places.iter().map(|place| place[axis]).min().unwrap_or(0);
        let corner = [low(0), low(1)];
        let tiles: Vec<[i64; 6]> = self
            .tiles
            .iter()
            .zip(&places)
            .map(|(tile, place)| {
                // A scene of a collection has no flips.
                let flags =
                    if self.sources.iter().any(|source| source.id == tile.source && !source.scenes.is_empty()) { 0 } else { self.turn.flags() };
                [tile.source, tile.at[0], tile.at[1], tile.alternative | flags, place[0] - corner[0], place[1] - corner[1]]
            })
            .collect();
        serde_json::json!({ "tool": self.tool.name(), "erase": self.erasing, "tiles": tiles, "item": self.item.unwrap_or(-1), "floor": self.floor,
            "terrain": self.terrain.filter(|_| self.joining), "along": self.along })
    }

    /// The points a pixel of this source's texture takes in the palette.
    fn zoom(source: &Source) -> f32 {
        (TILE / source.tile.max(1.)).clamp(0.25, 4.)
    }

    /// The tile of the shown source under a point of the window.
    fn tile_at(&self, at: Point<Pixels>) -> Option<[i64; 2]> {
        let source = self.sources.get(self.source)?;
        let zoom = Self::zoom(source);
        let (x, y) = (f32::from(at.x - self.atlas.origin.x) / zoom, f32::from(at.y - self.atlas.origin.y) / zoom);
        source
            .tiles
            .iter()
            .find(|tile| {
                let [left, top, width, height] = tile.region;
                x >= left && x < left + width && y >= top && y < top + height
            })
            .map(|tile| tile.at)
    }

    /// Takes the tiles between two of them, as a pattern.
    fn select(&mut self, from: [i64; 2], to: [i64; 2]) {
        let Some(source) = self.sources.get(self.source) else {
            return;
        };
        let within = |axis: usize, value: i64| value >= from[axis].min(to[axis]) && value <= from[axis].max(to[axis]);
        self.tiles = source
            .tiles
            .iter()
            .filter(|tile| within(0, tile.at[0]) && within(1, tile.at[1]))
            .map(|tile| Tile { source: source.id, at: tile.at, alternative: 0 })
            .collect();
    }

    /// The brush keeps its terrain while the TileSet has it.
    fn set_terrains(&mut self, terrains: Vec<Vec<Terrain>>) {
        let kept = self.terrain.filter(|[group, index]| terrains.get(*group).is_some_and(|group| *index < group.len()));
        self.terrain = kept.or_else(|| terrains.iter().position(|group| !group.is_empty()).map(|group| [group, 0]));
        self.joining &= self.terrain.is_some();
        self.terrains = terrains;
    }

    fn receive(&mut self, library: String, mut sources: Vec<Source>, items: Vec<Named>) {
        for source in &mut sources {
            let png = std::mem::take(&mut source.png);
            source.picture = decode_base64(&png).filter(|bytes| !bytes.is_empty()).map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
        }
        self.library = library;
        self.sources = sources;
        self.items = items;
        self.source = self.source.min(self.sources.len().saturating_sub(1));
        // The brush keeps only what this palette has.
        let sources = &self.sources;
        self.tiles.retain(|tile| {
            sources.iter().any(|source| {
                source.id == tile.source
                    && (source.tiles.iter().any(|other| other.at == tile.at && other.alternatives.contains(&tile.alternative))
                        || source.scenes.iter().any(|scene| scene.id == tile.alternative))
            })
        });
        if self.item.is_none_or(|item| self.items.iter().all(|other| other.id != item)) {
            self.item = self.items.first().map(|item| item.id);
        }
        if self.tiles.is_empty() {
            self.choose_first();
        }
    }

    /// The first tile of the shown source, so that a click paints at once.
    fn choose_first(&mut self) {
        self.tiles = self
            .sources
            .get(self.source)
            .and_then(|source| {
                let tile = source.tiles.first().map(|tile| Tile { source: source.id, at: tile.at, alternative: 0 });
                tile.or_else(|| source.scenes.first().map(|scene| Tile { source: source.id, at: [0, 0], alternative: scene.id }))
            })
            .into_iter()
            .collect();
    }

    /// The library's name in the keys of its meshes' pictures.
    fn item_key(&self, id: i64) -> String {
        format!("{}{}:{id}", crate::previews::ITEM, self.library)
    }

    /// The pictures the palette of a GridMap needs.
    pub(crate) fn pictures(&self) -> impl Iterator<Item = (String, serde_json::Value)> + '_ {
        self.items.iter().filter(|_| self.path.is_some()).map(|item| (self.item_key(item.id), serde_json::json!({ "item": item.id })))
    }
}

impl Workbench {
    /// Whether the selected node has cells this scene may write.
    pub(crate) fn paintable(&self) -> bool {
        self.selected_paths.len() == 1
            && self.nodes.iter().any(|row| {
                row.path == self.selection && matches!(row.class.as_str(), "TileMapLayer" | "GridMap") && (row.local || row.inherited || row.editable)
            })
    }

    pub(crate) fn painting(&self) -> bool {
        self.cells.path.is_some()
    }

    /// Opens or closes the palette of the selected node.
    pub(crate) fn toggle_cells(&mut self) {
        if self.painting() {
            self.stop_cells();
            return;
        }
        if self.busy() || !self.paintable() {
            return;
        }
        self.leave_camera_view();
        self.canvas_presets = false;
        self.add_palette = false;
        let path = self.selection.clone();
        self.cells = Cells { path: Some(path), ..Default::default() };
        self.previews.forget_items();
        self.request_palette();
        self.update_gizmo();
        self.status = "Clic pour peindre · Échap pour finir".into();
    }

    /// Asks for the palette, which Godot sends if it is not the one shown.
    fn request_palette(&mut self) {
        if let Some(path) = self.cells.path.clone() {
            self.send(&format!("cells_start {}", serde_json::json!({ "path": path, "signature": self.cells.signature })));
            self.send_brush();
        }
    }

    pub(crate) fn stop_cells(&mut self) -> bool {
        if self.cells.path.take().is_none() {
            return false;
        }
        self.send("cells_stop");
        self.update_gizmo();
        self.status.clear();
        true
    }

    /// After a reload or a new selection: painting goes on only on the same node.
    pub(crate) fn follow_cells(&mut self) {
        if self.cells.path.is_none() {
            return;
        }
        if self.cells.path.as_ref() == Some(&self.selection) && self.paintable() {
            self.request_palette();
        } else {
            self.stop_cells();
        }
    }

    fn send_brush(&mut self) {
        let brush = self.cells.brush();
        self.send(&format!("cells_brush {brush}"));
    }

    fn turn_brush(&mut self, turn: Turn) {
        self.cells.turn = self.cells.turn.then(turn);
        self.send_brush();
    }

    fn change_floor(&mut self, by: i64) {
        self.cells.floor = (self.cells.floor + by).clamp(-32000, 32000);
        self.send_brush();
    }

    /// Godot's keys of its tile editor, while painting.
    pub(crate) fn cells_key(&mut self, key: &gpui::Keystroke) -> bool {
        if !self.painting() || key.modifiers.platform || key.modifiers.control || key.modifiers.alt || self.typing() {
            return false;
        }
        if key.key == "escape" {
            // A stroke in progress is dropped first.
            return self.viewport_drag.is_none() && self.stop_cells();
        }
        if self.viewport_drag.is_some() {
            return false;
        }
        let tiles = self.cells.items.is_empty();
        match key.key.as_str() {
            "e" => self.cells.erasing = !self.cells.erasing,
            "z" if tiles => self.cells.turn = self.cells.turn.then(Turn::LEFT),
            "x" if tiles => self.cells.turn = self.cells.turn.then(Turn::RIGHT),
            "c" if tiles => self.cells.turn = self.cells.turn.then(Turn::MIRROR_X),
            "v" if tiles => self.cells.turn = self.cells.turn.then(Turn::MIRROR_Y),
            "s" if !tiles => {
                self.send("cells_turn 1");
                return true;
            }
            other => match Tool::ALL.iter().find(|tool| tool.4 == other) {
                Some(tool) => self.cells.tool = tool.0,
                None => return false,
            },
        }
        self.send_brush();
        true
    }

    pub(crate) fn on_cells_palette(&mut self, message: payload::CellsPalette, cx: &mut Context<Self>) -> Flow {
        let payload::CellsPalette { path, library, signature, terrains, sources, items } = message;
        if self.cells.path.as_ref() == Some(&path) {
            self.cells.signature = signature;
            self.cells.set_terrains(terrains);
            self.cells.receive(library, sources, items);
            self.send_brush();
            self.request_previews();
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_cells_end(&mut self, message: payload::CellsEnd, cx: &mut Context<Self>) -> Flow {
        let payload::CellsEnd { id, error, path, property, before, after, order, picked } = message;
        if self.viewport_drag.as_ref().is_none_or(|drag| drag.id != id) {
            return Flow::Break(None);
        }
        self.viewport_drag = None;
        if let Some(picked) = picked {
            match picked {
                payload::Picked::Tile([source, x, y, alternative]) => {
                    self.cells.joining = false;
                    self.cells.source = self.cells.sources.iter().position(|other| other.id == source).unwrap_or(self.cells.source);
                    self.cells.turn = Turn::from_flags(alternative);
                    self.cells.tiles = vec![Tile { source, at: [x, y], alternative: alternative & !FLAGS }];
                }
                payload::Picked::Item(item) => self.cells.item = Some(item),
            }
            // As in Godot, the picker gives way to the brush.
            self.cells.tool = Tool::Paint;
            self.cells.erasing = false;
            self.send_brush();
        }
        if before != after {
            let result = self
                .document
                .set_cells(&path, &property, before.as_ref(), after.as_ref(), &order)
                .and_then(|change| change.map_or(Ok(()), |change| self.document.commit_reload(change)));
            match result {
                Ok(()) => self.status = "Cellules modifiées.".into(),
                Err(error) => {
                    assert!(self.verify.is_none(), "cells failed: {error}");
                    self.send("cells_refused");
                    self.status = error;
                }
            }
        }
        if let Some(error) = error {
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    /// The button of the view's header, for a node with cells.
    pub(crate) fn cells_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        (self.paintable() || self.painting()).then(|| {
            theme::icon_control(icons::PAINT, self.painting())
                .id("paint-cells")
                .relative()
                .tooltip(theme::hint("Peindre les cellules"))
                .children(self.property_point("cells:open".into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.toggle_cells();
                        cx.notify();
                    }),
                )
        })
    }

    /// The tools, then the tiles or the meshes, above the view.
    pub(crate) fn cells_panel(&self, cx: &mut Context<Self>) -> Div {
        let cells = &self.cells;
        let meshes = !cells.items.is_empty();
        let button = |id: &'static str, icon: &'static str, hint: String, active: bool, cx: &mut Context<Self>, act: fn(&mut Self)| {
            theme::icon_control(icon, active)
                .id(id)
                .size(theme::tall(24.))
                .relative()
                .tooltip(theme::hint(hint))
                .children(self.property_point(format!("cells:{id}"), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        act(this);
                        cx.notify();
                    }),
                )
        };
        // Each group stays whole; a narrow view puts them on several lines.
        let mut tools = div().flex().flex_wrap().items_center().gap_1().min_w_0();
        for (tool, name, icon, label, key) in Tool::ALL {
            let set: fn(&mut Self) = match tool {
                Tool::Paint => |this| this.choose_tool(Tool::Paint),
                Tool::Rect => |this| this.choose_tool(Tool::Rect),
                Tool::Fill => |this| this.choose_tool(Tool::Fill),
                Tool::Pick => |this| this.choose_tool(Tool::Pick),
            };
            tools = tools.child(button(name, icon, format!("{label} · {}", key.to_uppercase()), cells.tool == tool, cx, set));
        }
        tools = tools.child(theme::separator()).child(button("erase", icons::ERASER, "Gomme · E".into(), cells.erasing, cx, |this| {
            this.cells.erasing = !this.cells.erasing;
            this.send_brush();
        }));
        tools = tools.child(theme::separator());
        if meshes {
            for (axis, id, act) in [
                ("X", "turn-x", (|this| this.send("cells_turn 0")) as fn(&mut Self)),
                ("Y", "turn-y", |this| this.send("cells_turn 1")),
                ("Z", "turn-z", |this| this.send("cells_turn 2")),
            ] {
                let key = if axis == "Y" { " · S" } else { "" };
                tools = tools.child(
                    theme::tool_group()
                        .child(button(id, icons::ROTATE_RIGHT, format!("Tourner autour de {axis}{key}"), false, cx, act))
                        .child(div().text_size(theme::text(10.)).text_color(rgb(theme::get().muted)).child(axis)),
                );
            }
            tools = tools.child(theme::separator()).child(
                theme::tool_group()
                    .child(button("floor-down", icons::NEXT, "Étage au-dessous".into(), false, cx, |this| this.change_floor(-1)))
                    .child(div().text_size(theme::text(11.)).child(format!("Étage {}", cells.floor)))
                    .child(button("floor-up", icons::PREVIOUS, "Étage au-dessus".into(), false, cx, |this| this.change_floor(1))),
            );
        } else {
            tools = tools
                .child(button("turn-left", icons::ROTATE_LEFT, "Tourner à gauche · Z".into(), false, cx, |this| this.turn_brush(Turn::LEFT)))
                .child(button("turn-right", icons::ROTATE_RIGHT, "Tourner à droite · X".into(), false, cx, |this| this.turn_brush(Turn::RIGHT)))
                .child(button("mirror-x", icons::MIRROR_X, "Miroir horizontal · C".into(), false, cx, |this| this.turn_brush(Turn::MIRROR_X)))
                .child(button("mirror-y", icons::MIRROR_Y, "Miroir vertical · V".into(), false, cx, |this| this.turn_brush(Turn::MIRROR_Y)));
        }
        let bar = div().flex().flex_wrap().items_center().gap_2().child(tools).children((cells.sources.len() > 1 || cells.terrain.is_some()).then(|| self.source_tabs(cx)));
        let palette = if meshes {
            self.mesh_palette(cx).into_any_element()
        } else if cells.joining {
            self.terrain_palette(cx).into_any_element()
        } else {
            match cells.sources.get(cells.source) {
                Some(source) if !source.scenes.is_empty() => self.scene_palette(source, cx).into_any_element(),
                Some(source) => self.atlas_palette(source, cx).into_any_element(),
                None => div()
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().muted))
                    .child("Rien à peindre : donnez un TileSet ou une MeshLibrary à ce nœud dans l’inspecteur.")
                    .into_any_element(),
            }
        };
        div().flex_none().flex().flex_col().gap_2().p_2().bg(rgb(theme::get().chrome)).child(bar).child(palette)
    }

    fn choose_tool(&mut self, tool: Tool) {
        self.cells.tool = tool;
        self.send_brush();
    }

    fn source_tabs(&self, cx: &mut Context<Self>) -> Div {
        div().flex().flex_wrap().gap_1().children(self.cells.sources.iter().enumerate().map(|(index, source)| {
            theme::control(source.name.clone(), index == self.cells.source && !self.cells.joining)
                .h(theme::tall(22.))
                .relative()
                .text_size(theme::text(11.))
                .children(self.property_point(format!("cells:source:{}", source.id), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.cells.source = index;
                        this.cells.joining = false;
                        this.cells.turn = Turn::default();
                        this.cells.choose_first();
                        this.send_brush();
                        cx.notify();
                    }),
                )
        }))
        .children(self.cells.terrain.map(|_| {
            theme::control("Terrains", self.cells.joining).h(theme::tall(22.)).relative().text_size(theme::text(11.)).children(self.property_point("cells:terrains".into(), cx)).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.cells.joining = true;
                    this.start_painting();
                    cx.notify();
                }),
            )
        }))
    }

    /// The terrains of the TileSet, and how they join.
    fn terrain_palette(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ways = [(false, "Raccorder", "cells:connect", "Rejoint les cellules voisines du même terrain"), (true, "Chemin", "cells:path", "Rejoint seulement les cellules du tracé")];
        let ways = ways.map(|(along, label, point, hint)| {
            theme::control(label, self.cells.along == along)
                .id(point)
                .h(theme::tall(22.))
                .relative()
                .text_size(theme::text(11.))
                .tooltip(theme::hint(hint))
                .children(self.property_point(point.into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.cells.along = along;
                        this.send_brush();
                        cx.notify();
                    }),
                )
        });
        let terrains = self.cells.terrains.iter().enumerate().flat_map(|(group, terrains)| terrains.iter().enumerate().map(move |(index, terrain)| ([group, index], terrain)));
        let chips: Vec<Div> = terrains
            .map(|(place, terrain)| {
                let color = u32::from_str_radix(&terrain.color, 16).unwrap_or(0xffffff);
                theme::control(terrain.name.clone(), self.cells.terrain == Some(place))
                    .h(theme::tall(24.))
                    .gap_1()
                    .relative()
                    .text_size(theme::text(11.))
                    .border_l_4()
                    .border_color(rgb(color))
                    .children(self.property_point(format!("cells:terrain:{}:{}", place[0], place[1]), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.cells.terrain = Some(place);
                            this.start_painting();
                            cx.notify();
                        }),
                    )
            })
            .collect();
        div()
            .id("cells-terrains")
            .max_h(px(PALETTE_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .child(theme::tool_group().children(ways))
            .child(div().flex().flex_wrap().gap_1().children(chips))
    }

    /// The texture of a source. A click takes a tile, a drag takes a pattern.
    fn atlas_palette(&self, source: &Source, cx: &mut Context<Self>) -> Div {
        let zoom = Cells::zoom(source);
        let (width, height) = (px(source.size[0] * zoom), px(source.size[1] * zoom));
        let entity = cx.entity();
        let regions: Vec<([f32; 4], bool)> = source
            .tiles
            .iter()
            .map(|tile| (tile.region, self.cells.tiles.iter().any(|chosen| chosen.source == source.id && chosen.at == tile.at)))
            .collect();
        let drawing = canvas(
            move |bounds: Bounds<Pixels>, _, cx: &mut gpui::App| {
                entity.update(cx, |this, _| this.cells.atlas = bounds);
            },
            move |bounds, (), window, _| {
                for (chosen, ([left, top, width, height], _)) in [false, true]
                    .into_iter()
                    .flat_map(|chosen| regions.iter().filter(move |region| region.1 == chosen).map(move |region| (chosen, region)))
                {
                    let origin = bounds.origin + point(px(left * zoom), px(top * zoom));
                    let area = Bounds::new(origin, size(px(width * zoom), px(height * zoom)));
                    let color = if chosen { rgb(theme::get().accent) } else { rgba(0xffffff28) };
                    window.paint_quad(outline(area, color, gpui::BorderStyle::Solid).border_widths(px(if chosen { 2. } else { 0.5 })));
                }
            },
        )
        .absolute()
        .inset_0();
        // Other versions of the chosen tile, which the TileSet names by number.
        let chosen = self.cells.tiles.first().filter(|_| self.cells.tiles.len() == 1);
        let alternatives = chosen
            .and_then(|chosen| source.tiles.iter().find(|tile| chosen.source == source.id && tile.at == chosen.at))
            .filter(|tile| tile.alternatives.len() > 1)
            .map(|tile| {
                let current = chosen.map(|chosen| chosen.alternative);
                div().flex().flex_none().flex_wrap().gap_1().children(tile.alternatives.iter().map(|&alternative| {
                    theme::control(if alternative == 0 { "Base".to_owned() } else { format!("Variante {alternative}") }, current == Some(alternative))
                        .h(theme::tall(20.))
                        .relative()
                        .text_size(theme::text(10.))
                        .children(self.property_point(format!("cells:alternative:{alternative}"), cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some(tile) = this.cells.tiles.first_mut() {
                                    tile.alternative = alternative;
                                }
                                this.send_brush();
                                cx.notify();
                            }),
                        )
                }))
            });
        div().flex().flex_col().gap_1().children(alternatives).child(
            div().id("cells-atlas").max_h(px(PALETTE_HEIGHT)).w_full().overflow_scroll().rounded(crate::theme::small()).bg(rgb(theme::get().field)).child(
                div()
                    .relative()
                    .flex_none()
                    .w(width)
                    .h(height)
                    .cursor_pointer()
                    .children(source.picture.clone().map(|picture| gpui::img(picture).w(width).h(height)))
                    .child(drawing)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            window.focus(&this.focus, cx);
                            if let Some(tile) = this.cells.tile_at(event.position) {
                                this.cells.selecting = Some(tile);
                                this.cells.turn = Turn::default();
                                this.cells.select(tile, tile);
                                this.start_painting();
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button != Some(MouseButton::Left) {
                            this.cells.selecting = None;
                            return;
                        }
                        if let (Some(from), Some(to)) = (this.cells.selecting, this.cells.tile_at(event.position)) {
                            this.cells.select(from, to);
                            this.send_brush();
                            cx.notify();
                        }
                    })),
            ),
        )
    }

    /// Choosing in the palette goes back to painting, as in Godot.
    fn start_painting(&mut self) {
        self.cells.erasing = false;
        if self.cells.tool == Tool::Pick {
            self.cells.tool = Tool::Paint;
        }
        self.send_brush();
    }

    fn scene_palette(&self, source: &Source, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = source.id;
        div().id("cells-scenes").max_h(px(PALETTE_HEIGHT)).overflow_y_scroll().flex().flex_wrap().gap_1().children(source.scenes.iter().map(
            |scene| {
                let tile = Tile { source: id, at: [0, 0], alternative: scene.id };
                theme::control(scene.name.clone(), self.cells.tiles.contains(&tile)).h(theme::tall(24.)).text_size(theme::text(11.)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.cells.tiles = vec![tile];
                        this.start_painting();
                        cx.notify();
                    }),
                )
            },
        ))
    }

    fn mesh_palette(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().id("cells-meshes").max_h(px(PALETTE_HEIGHT)).overflow_y_scroll().flex().flex_wrap().gap_1().children(self.cells.items.iter().map(
            |item| {
                let (id, chosen) = (item.id, self.cells.item == Some(item.id));
                let picture = self.previews.picture(&self.cells.item_key(id));
                div()
                    .relative()
                    .w(px(72.))
                    .p_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .rounded(crate::theme::small())
                    .border_1()
                    .border_color(rgb(if chosen { theme::get().accent } else { theme::get().chrome }))
                    .bg(rgb(if chosen { theme::get().selected } else { theme::get().field }))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::get().hover)))
                    .children(self.property_point(format!("cells:item:{id}"), cx))
                    .child(match picture {
                        Some(picture) => div().child(gpui::img(picture).size(px(44.))),
                        None => div().size(px(44.)),
                    })
                    .child(div().w_full().truncate().text_center().text_size(theme::text(10.)).child(item.name.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.cells.item = Some(id);
                            this.start_painting();
                            cx.notify();
                        }),
                    )
            },
        ))
    }

    /// The pixel of a tile in the palette, for the tests.
    pub(crate) fn palette_tile(&self, at: [i64; 2]) -> Point<Pixels> {
        let source = &self.cells.sources[self.cells.source];
        let [left, top, width, height] = source.tiles.iter().find(|tile| tile.at == at).expect("a tile of the source").region;
        let zoom = Cells::zoom(source);
        self.cells.atlas.origin + point(px((left + width / 2.) * zoom), px((top + height / 2.) * zoom))
    }

    /// Whether the palette is here, for the tests.
    pub(crate) fn palette_ready(&self) -> bool {
        !self.cells.items.is_empty() || !self.cells.sources.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atlas() -> Source {
        let tile = |x: i64, y: i64| AtlasTile { at: [x, y], region: [x as f32 * 16., y as f32 * 16., 16., 16.], alternatives: vec![0] };
        Source {
            id: 3,
            name: "tuiles".into(),
            size: [32., 32.],
            tile: 16.,
            tiles: vec![tile(0, 0), tile(1, 0), tile(0, 1), tile(1, 1)],
            scenes: vec![],
            png: String::new(),
            picture: None,
        }
    }

    #[test]
    fn turns_and_mirrors_as_godot_flags() {
        let right = Turn::default().then(Turn::RIGHT);
        assert_eq!(right.flags(), TRANSPOSE | FLIP_H, "Godot's quarter turn to the right");
        assert_eq!(right.then(Turn::RIGHT).flags(), FLIP_H | FLIP_V);
        assert_eq!(right.then(Turn::LEFT), Turn::default());
        assert_eq!(Turn::default().then(Turn::MIRROR_X).flags(), FLIP_H);
        for flags in 0..8 {
            assert_eq!(Turn::from_flags(flags * FLIP_H).flags(), flags * FLIP_H);
        }
    }

    #[test]
    fn a_pattern_turns_with_its_tiles() {
        let mut cells = Cells { sources: vec![atlas()], ..Default::default() };
        cells.select([0, 0], [1, 0]);
        assert_eq!(cells.brush()["tiles"], serde_json::json!([[3, 0, 0, 0, 0, 0], [3, 1, 0, 0, 1, 0]]));
        cells.turn = Turn::RIGHT;
        let flags = TRANSPOSE | FLIP_H;
        assert_eq!(
            cells.brush()["tiles"],
            serde_json::json!([[3, 0, 0, flags, 0, 0], [3, 1, 0, flags, 0, 1]]),
            "side by side becomes one above the other"
        );
    }

    #[test]
    fn finds_the_tile_under_the_pointer() {
        let cells = Cells { sources: vec![atlas()], atlas: Bounds::new(point(px(10.), px(20.)), size(px(64.), px(64.))), ..Default::default() };
        assert_eq!(cells.tile_at(point(px(12.), px(22.))), Some([0, 0]));
        assert_eq!(cells.tile_at(point(px(60.), px(60.))), Some([1, 1]));
        assert_eq!(cells.tile_at(point(px(90.), px(60.))), None);
    }

    #[test]
    fn a_new_palette_keeps_only_the_tiles_it_has() {
        let mut cells = Cells { tiles: vec![Tile { source: 9, at: [0, 0], alternative: 0 }], ..Default::default() };
        cells.receive("tiles.tres".into(), vec![atlas()], vec![]);
        assert_eq!(cells.tiles, [Tile { source: 3, at: [0, 0], alternative: 0 }], "the first tile instead");
        cells.select([1, 1], [1, 1]);
        cells.receive("tiles.tres".into(), vec![atlas()], vec![]);
        assert_eq!(cells.tiles, [Tile { source: 3, at: [1, 1], alternative: 0 }]);
    }
}
