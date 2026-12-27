//! The TileSet panel: its sources on the left, the image of the shown one in
//! the middle, where the pointer works, and the settings of the view.

use super::{CENTER, Drag, Source, TileSets, Version, View, away};
use crate::files::{ProjectFileDrag, SceneFileDrag};
use crate::{Workbench, icons, layout::Panel, theme};
use crate::system::PathText as _;
use gpui::{
    Bounds, Context, ContentMask, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, Window, canvas, div,
    fill, outline, point, prelude::*, px, rgb, rgba, size,
};
use serde_json::json;
use std::collections::HashSet;

/// The width a tile aims for before the user zooms.
const TILE: f32 = 48.;
const SOURCES: f32 = 168.;
const SETTINGS: f32 = 292.;
/// How near a point of a polygon the pointer takes it, in points.
const NEAR: f32 = 8.;
/// The side of the collision editor.
pub(super) const SHAPE: f32 = 176.;

/// A color of Godot, `rrggbb` or `rrggbbaa`, with this opacity.
fn tint(color: &str, alpha: u32) -> gpui::Rgba {
    rgba((u32::from_str_radix(color.get(..6).unwrap_or("ffffff"), 16).unwrap_or(0xffffff) << 8) | alpha)
}

/// Draws a closed shape.
fn polygon(points: &[Point<Pixels>], color: gpui::Rgba, window: &mut Window) {
    let mut path = PathBuilder::fill();
    for (index, at) in points.iter().enumerate() {
        if index == 0 { path.move_to(*at) } else { path.line_to(*at) }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn square(center: Point<Pixels>, side: f32) -> Bounds<Pixels> {
    Bounds::new(center - point(px(side / 2.), px(side / 2.)), size(px(side), px(side)))
}

impl TileSets {
    /// The points of a pixel of the image.
    fn scale(&self) -> f32 {
        self.zoom.unwrap_or_else(|| self.atlas().map_or(1., |atlas| (TILE / atlas.region[0].max(1) as f32).clamp(0.25, 8.)))
    }

    /// The pixel of the image under a point of the window.
    fn pixel(&self, at: Point<Pixels>) -> [f32; 2] {
        [f32::from(at.x - self.atlas.left()) / self.scale(), f32::from(at.y - self.atlas.top()) / self.scale()]
    }

    fn cell_under(&self, at: Point<Pixels>) -> Option<[i64; 2]> {
        let [x, y] = self.pixel(at);
        self.atlas()?.cell(x, y)
    }

    /// The points of a pixel of the tile in the collision editor.
    fn shape_scale(&self) -> f32 {
        let longest = match (self.atlas(), self.first()) {
            (Some(atlas), Some((tile, _))) => {
                let [_, _, width, height] = atlas.area(tile.at, tile.size);
                width.max(height)
            }
            _ => 16.,
        };
        // Some room around the tile: a polygon may leave it.
        SHAPE / (longest * 1.25).max(1.)
    }

    /// The points of the polygon being changed, or of the shown one.
    pub(super) fn points(&self) -> Vec<[f32; 2]> {
        self.draft.clone().unwrap_or_else(|| self.polygons().get(self.polygon).map(|polygon| polygon.points.clone()).unwrap_or_default())
    }

    fn shape_place(&self, [x, y]: [f32; 2]) -> Point<Pixels> {
        let scale = self.shape_scale();
        self.shape.center() + point(px(x * scale), px(y * scale))
    }

    /// The place under the pointer from the tile's center, on half pixels.
    fn shape_point(&self, at: Point<Pixels>) -> [f32; 2] {
        let from = at - self.shape.center();
        let snap = |value: Pixels| (f32::from(value) / self.shape_scale() * 2.).round() / 2.;
        [snap(from.x), snap(from.y)]
    }
}

impl Workbench {
    pub(crate) fn tile_set_button(&self, cx: &mut Context<Self>) -> Option<Div> {
        let shown = self.panel_shown(Panel::TileSet);
        (shown || self.tile_layer().is_some()).then(|| {
            theme::control("TileSet", shown)
                .relative()
                .flex_none()
                .h(theme::tall(23.))
                .text_size(theme::text(11.))
                .children(self.property_point("tileset:open".into(), cx))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.toggle_panel(Panel::TileSet, cx)))
        })
    }

    /// A button of the panel that takes one line of text.
    pub(crate) fn tile_button(
        &self,
        label: impl Into<gpui::SharedString>,
        point: String,
        active: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self) + 'static,
    ) -> Div {
        theme::control(label, active).relative().flex_none().h(theme::tall(22.)).text_size(theme::text(11.)).children(self.property_point(point, cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                act(this);
                cx.notify();
            }),
        )
    }

    pub(super) fn tile_icon(
        &self,
        icon: &str,
        hint: &'static str,
        point: String,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self) + 'static,
    ) -> gpui::Stateful<Div> {
        theme::icon_quiet(icon)
            .id(point.clone())
            .size(theme::tall(20.))
            .relative()
            .tooltip(theme::hint(hint))
            .children(self.property_point(point, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    act(this);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    pub(crate) fn tile_set_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let sets = &self.tile_sets;
        let views = [(View::Tiles, "Tuiles"), (View::Terrains, "Terrains"), (View::Collisions, "Collisions"), (View::Layers, "Réglages")];
        let views = theme::tool_group().children(views.map(|(view, label)| {
            self.tile_button(label, format!("tileset:view:{view:?}"), sets.view == view, cx, move |this| {
                this.tile_sets.view = view;
                this.tile_sets.drag = None;
                this.tile_sets.draft = None;
            })
        }));
        let zoom = theme::tool_group()
            .child(self.tile_button("−", "tileset:zoom:out".into(), false, cx, |this| this.zoom_tiles(0.5)))
            .child(self.tile_button("+", "tileset:zoom:in".into(), false, cx, |this| this.zoom_tiles(2.)));
        let message = |text: &str| div().p_2().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(text.to_owned());
        let body = if sets.path.is_none() {
            message("Sélectionnez un TileMapLayer pour modifier son TileSet.")
        } else if !sets.present {
            message("Ce nœud n’a pas encore de TileSet.").flex().flex_col().items_start().gap_2().child(self.tile_button(
                "Créer un TileSet",
                "tileset:create".into(),
                false,
                cx,
                |this| {
                    if let Err(error) = this.new_resource("tile_set", "TileSet") {
                        this.status = error;
                    }
                },
            ))
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(self.tile_sources(cx))
                .child(self.tile_atlas(cx))
                .child(
                    div()
                        .id("tileset-settings")
                        .w(px(SETTINGS))
                        .h_full()
                        .flex_none()
                        .overflow_y_scroll()
                        .border_l_1()
                        .border_color(rgb(palette.border))
                        .p_2()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_size(theme::text(11.))
                        .children((!sets.readonly.is_empty()).then(|| div().text_color(rgb(palette.warning)).child(sets.readonly.clone())))
                        .children(self.tile_settings(cx)),
                )
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.field))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.tile_sets.active = true))
            .child(self.pane_header(Panel::TileSet, "", Some([views, zoom]), cx))
            .child(body)
    }

    fn zoom_tiles(&mut self, by: f32) {
        self.tile_sets.zoom = Some((self.tile_sets.scale() * by).clamp(0.125, 32.));
    }

    fn tile_sources(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::get();
        let row = |source: &Source, cx: &mut Context<Self>| {
            let id = source.id;
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .h(theme::tall(24.))
                .px_2()
                .cursor_pointer()
                .text_size(theme::text(11.))
                .bg(rgb(if self.tile_sets.source == Some(id) { palette.selected } else { palette.field }))
                .hover(|style| style.bg(rgb(palette.hover)))
                .children(self.property_point(format!("tileset:source:{id}"), cx))
                .child(theme::icon(if source.atlas.is_some() { "ImageTexture" } else { "PackedScene" }, palette.text).size(px(14.)))
                .child(div().flex_1().min_w_0().truncate().child(source.name.clone()))
                .child(self.tile_icon(icons::REMOVE, "Retirer cette source", format!("tileset:source:remove:{id}"), cx, move |this| {
                    this.change_tile_set(json!({ "op": "source_remove", "source": id }));
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.tile_sets.source = Some(id);
                        this.tile_sets.chosen.clear();
                        this.tile_sets.draft = None;
                        this.tile_sets.zoom = None;
                        cx.notify();
                    }),
                )
        };
        let rows: Vec<Div> = self.tile_sets.sources.iter().map(|source| row(source, cx)).collect();
        let highlight = |style: gpui::StyleRefinement| style.bg(rgb(theme::get().selected));
        div()
            .id("tileset-sources")
            .relative()
            .w(px(SOURCES))
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(palette.border))
            .drag_over::<ProjectFileDrag>(move |style, _, _, _| highlight(style))
            .drag_over::<SceneFileDrag>(move |style, _, _, _| highlight(style))
            .on_drop(cx.listener(|this, drag: &ProjectFileDrag, _, cx| {
                this.add_tile_source(&drag.resource_path());
                cx.notify();
            }))
            .on_drop(cx.listener(|this, drag: &SceneFileDrag, _, cx| {
                this.add_tile_source(&format!("res://{}", drag.0.slashed()));
                cx.notify();
            }))
            .children(rows)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(48.))
                    .p_2()
                    .text_size(theme::text(11.))
                    .text_color(rgb(palette.muted))
                    .children(self.property_point("tileset:drop".into(), cx))
                    .child("Glissez ici une image ou une scène depuis Fichiers."),
            )
    }

    /// The image of the shown source, with what the view changes drawn over it.
    fn tile_atlas(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::get();
        let sets = &self.tile_sets;
        let pane = div().id("tileset-atlas").flex_1().min_w_0().h_full().overflow_scroll();
        let Some((source, atlas)) = sets.shown().and_then(|source| Some((source, source.atlas.as_ref()?))) else {
            let scenes = sets.shown().map(|source| self.tile_scenes(source, cx));
            let empty = scenes.is_none().then_some("Ajoutez une image : ses tuiles se créent aussitôt.");
            return pane.p_2().text_size(theme::text(11.)).text_color(rgb(palette.muted)).children(empty).children(scenes);
        };
        let (picture, image) = sets.pictures.get(&source.picture).map_or((None, [0.; 2]), |(picture, size)| (Some(picture.clone()), *size));
        let scale = sets.scale();
        let (width, height) = (px(image[0] * scale), px(image[1] * scale));
        let place = move |bounds: Bounds<Pixels>, [x, y, width, height]: [f32; 4]| {
            Bounds::new(bounds.origin + point(px(x * scale), px(y * scale)), size(px(width * scale), px(height * scale)))
        };
        let tiles: Vec<([f32; 4], bool)> =
            atlas.tiles.iter().map(|tile| (atlas.area(tile.at, tile.size), sets.chosen.iter().any(|chosen| chosen[..2] == tile.at))).collect();
        let taken: HashSet<[i64; 2]> =
            atlas.tiles.iter().flat_map(|tile| (0..tile.size[0]).flat_map(move |x| (0..tile.size[1]).map(move |y| [tile.at[0] + x, tile.at[1] + y]))).collect();
        let free: Vec<[f32; 4]> = (0..atlas.grid[1])
            .flat_map(|y| (0..atlas.grid[0]).map(move |x| [x, y]))
            .filter(|cell| !taken.contains(cell))
            .map(|cell| atlas.area(cell, [1, 1]))
            .collect();
        let dragged = match &sets.drag {
            Some(Drag::Cells { from, to, create, .. }) => {
                let low = [from[0].min(to[0]), from[1].min(to[1])];
                let size = [(from[0] - to[0]).abs() + 1, (from[1] - to[1]).abs() + 1];
                Some((atlas.area(low, size), *create))
            }
            _ => None,
        };
        let bits = if sets.view == View::Terrains { self.terrain_marks() } else { Vec::new() };
        let shapes = if sets.view == View::Collisions { self.collision_marks() } else { Vec::new() };
        let entity = cx.entity();
        let drawing = canvas(
            move |bounds: Bounds<Pixels>, _, cx: &mut gpui::App| entity.update(cx, |this, _| this.tile_sets.atlas = bounds),
            move |bounds, (), window, _| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for area in &free {
                        window.paint_quad(fill(place(bounds, *area), rgba(0x00000070)));
                        window.paint_quad(outline(place(bounds, *area), rgba(0xffffff18), gpui::BorderStyle::Solid));
                    }
                    for points in &shapes {
                        let points: Vec<_> = points.iter().map(|[x, y]| bounds.origin + point(px(x * scale), px(y * scale))).collect();
                        polygon(&points, rgba(0x3fa7ff80), window);
                    }
                    for ([x, y], side, color) in &bits {
                        let center = bounds.origin + point(px(x * scale), px(y * scale));
                        window.paint_quad(fill(square(center, side * scale), *color).corner_radii(px(2.)));
                    }
                    for (area, chosen) in tiles.iter().filter(|tile| !tile.1).chain(tiles.iter().filter(|tile| tile.1)) {
                        let color = if *chosen { rgb(theme::get().accent) } else { rgba(0xffffff40) };
                        window.paint_quad(outline(place(bounds, *area), color, gpui::BorderStyle::Solid).border_widths(px(if *chosen { 2. } else { 1. })));
                    }
                    if let Some((area, create)) = dragged {
                        let color = if create { rgb(theme::get().warning) } else { rgb(theme::get().accent) };
                        window.paint_quad(outline(place(bounds, area), color, gpui::BorderStyle::Solid).border_widths(px(2.)));
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        pane.child(
            div()
                .relative()
                .flex_none()
                .m_2()
                .w(width)
                .h(height)
                .cursor_pointer()
                .children(picture.map(|picture| gpui::img(picture).w(width).h(height)))
                .child(drawing)
                .children(self.point_of("tileset:atlas".into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        window.focus(&this.focus, cx);
                        this.number_input = None;
                        this.press_atlas(event.position, event.modifiers, this.tile_sets.erasing);
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        if this.tile_sets.view == View::Terrains {
                            this.press_atlas(event.position, event.modifiers, true);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                    if event.pressed_button.is_some() && this.drag_atlas(event.position) {
                        cx.notify();
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::release_atlas))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_atlas))
                .on_mouse_up(MouseButton::Right, cx.listener(Self::release_atlas))
                .on_mouse_up_out(MouseButton::Right, cx.listener(Self::release_atlas)),
        )
    }

    fn tile_scenes(&self, source: &Source, cx: &mut Context<Self>) -> Div {
        let id = source.id;
        div().flex().flex_col().gap_1().children(source.scenes.iter().map(|scene| {
            let index = scene.id;
            div().flex().items_center().gap_1().text_color(rgb(theme::get().text)).child(theme::icon("PackedScene", theme::get().text)).child(scene.name.clone()).child(
                self.tile_icon(icons::REMOVE, "Retirer cette scène", format!("tileset:scene:remove:{index}"), cx, move |this| {
                    this.change_tile_set(json!({ "op": "scene_remove", "source": id, "index": index }));
                }),
            )
        }))
    }

    /// The terrain bits of the shown set: their place in the image, their side and color.
    fn terrain_marks(&self) -> Vec<([f32; 2], f32, gpui::Rgba)> {
        let sets = &self.tile_sets;
        let (Some(atlas), Some(set)) = (sets.atlas(), sets.set.as_ref()) else { return Vec::new() };
        let Some(group) = set.terrain_sets.get(sets.terrain.0) else { return Vec::new() };
        let cell = [set.size[0] as f32, set.size[1] as f32];
        let side = cell[0].min(cell[1]) * 0.26;
        let mut marks = Vec::new();
        for tile in &atlas.tiles {
            let Some(data) = tile.versions.iter().find(|data| data.id == sets.version(tile.at)) else { continue };
            let [left, top, width, height] = atlas.area(tile.at, tile.size);
            for (bit, x, y) in std::iter::once((CENTER, 0., 0.)).chain(group.bits.iter().copied()) {
                let key = [tile.at[0], tile.at[1], data.id, bit];
                let terrain = match sets.painted.get(&key) {
                    Some(painted) => *painted,
                    None if data.terrain_set != sets.terrain.0 as i64 => None,
                    None if bit == CENTER => usize::try_from(data.terrain).ok(),
                    None => data.bits.get(&bit.to_string()).and_then(|terrain| usize::try_from(*terrain).ok()),
                };
                let color = terrain.and_then(|terrain| group.terrains.get(terrain)).map(|terrain| tint(&terrain.color, 0xe0));
                marks.push(([left + width / 2. + x * cell[0], top + height / 2. + y * cell[1]], side, color.unwrap_or(rgba(0xffffff14))));
            }
        }
        marks
    }

    /// The collision polygons of the shown layer, in pixels of the image.
    fn collision_marks(&self) -> Vec<Vec<[f32; 2]>> {
        let sets = &self.tile_sets;
        let Some(atlas) = sets.atlas() else { return Vec::new() };
        let mut marks = Vec::new();
        for tile in &atlas.tiles {
            let Some(data) = tile.versions.iter().find(|data| data.id == sets.version(tile.at)) else { continue };
            let [left, top, width, height] = atlas.area(tile.at, tile.size);
            for polygon in data.polygons.get(sets.layer).into_iter().flatten() {
                marks.push(polygon.points.iter().map(|[x, y]| [left + width / 2. + x, top + height / 2. + y]).collect());
            }
        }
        marks
    }

    fn press_atlas(&mut self, at: Point<Pixels>, modifiers: gpui::Modifiers, erase: bool) {
        let sets = &mut self.tile_sets;
        sets.pointer = at;
        if sets.view == View::Terrains {
            sets.drag = Some(Drag::Terrain { bits: Vec::new(), erase });
            self.drag_atlas(at);
            return;
        }
        let Some(cell) = sets.cell_under(at) else { return };
        let taken = sets.atlas().is_some_and(|atlas| atlas.tile_at(cell).is_some());
        let create = !taken && sets.view == View::Tiles && sets.editable();
        let add = !create && (modifiers.shift || crate::keys::command(modifiers));
        sets.drag = Some(Drag::Cells { from: cell, to: cell, create, merged: create && modifiers.shift, add });
    }

    /// Whether the pointer changed something of the drag.
    fn drag_atlas(&mut self, at: Point<Pixels>) -> bool {
        let sets = &mut self.tile_sets;
        let from = std::mem::replace(&mut sets.pointer, at);
        let cell = sets.cell_under(at);
        let terrain = sets.terrain.1;
        // A fast pointer jumps over bits: the stroke goes through them.
        let away = at - from;
        let steps = (f32::from(away.x).hypot(f32::from(away.y)) / 3.).ceil().clamp(1., 1000.) as usize;
        let met: Vec<_> = matches!(sets.drag, Some(Drag::Terrain { .. }))
            .then(|| (1..=steps).filter_map(|step| {
                let [x, y] = sets.pixel(from + away * (step as f32 / steps as f32));
                sets.bit_at(x, y)
            }).collect())
            .unwrap_or_default();
        match &mut sets.drag {
            Some(Drag::Cells { to, .. }) => cell.is_some_and(|cell| std::mem::replace(to, cell) != cell),
            Some(Drag::Terrain { bits, erase }) => {
                let before = bits.len();
                for bit in met {
                    if !bits.contains(&bit) {
                        bits.push(bit);
                        sets.painted.insert(bit, (!*erase).then_some(terrain));
                    }
                }
                bits.len() > before
            }
            _ => false,
        }
    }

    fn release_atlas(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let sets = &mut self.tile_sets;
        let source = sets.source;
        match sets.drag.take() {
            Some(Drag::Terrain { bits, erase }) if !bits.is_empty() => {
                let (group, terrain) = sets.terrain;
                let index = if erase { -1 } else { terrain as i64 };
                self.change_tile_set(json!({ "op": "terrain", "source": source, "set": group, "index": index, "tiles": bits }));
            }
            Some(Drag::Cells { from, to, create: true, merged, .. }) => {
                self.change_tile_set(json!({ "op": "tile_create", "source": source, "from": from, "to": to, "merged": merged }));
                // The first of the new tiles, once Godot has it.
                self.tile_sets.wanted = Some([from[0].min(to[0]), from[1].min(to[1]), 0]);
            }
            Some(Drag::Cells { from, to, add, .. }) => {
                let within = |at: [i64; 2]| (0..2).all(|axis| at[axis] >= from[axis].min(to[axis]) && at[axis] <= from[axis].max(to[axis]));
                let mut found: Vec<Version> = Vec::new();
                if let Some(atlas) = sets.atlas() {
                    let one = atlas.tile_at(from).filter(|_| from == to).map(|tile| tile.at);
                    found.extend(atlas.tiles.iter().filter(|tile| within(tile.at) || Some(tile.at) == one).map(|tile| [tile.at[0], tile.at[1], 0]));
                }
                if add {
                    // A tile chosen again leaves the choice, alone.
                    if let [tile] = found[..]
                        && sets.chosen.iter().any(|chosen| chosen[..2] == tile[..2])
                    {
                        sets.chosen.retain(|chosen| chosen[..2] != tile[..2]);
                    } else {
                        found.retain(|tile| sets.chosen.iter().all(|chosen| chosen[..2] != tile[..2]));
                        sets.chosen.extend(found);
                    }
                } else {
                    sets.chosen = found;
                }
                sets.polygon = 0;
                sets.draft = None;
            }
            other => {
                sets.drag = other;
                return;
            }
        }
        cx.notify();
    }

    /// The first chosen tile, large, with the points of its collision.
    pub(super) fn collision_editor(&self, cx: &mut Context<Self>) -> Div {
        let sets = &self.tile_sets;
        let palette = theme::get();
        let scale = sets.shape_scale();
        let picture = sets.shown().and_then(|source| {
            let (picture, image) = sets.pictures.get(&source.picture)?;
            let [left, top, width, height] = source.atlas.as_ref()?.area(sets.first()?.0.at, sets.first()?.0.size);
            let whole = gpui::img(picture.clone())
                .absolute()
                .left(px(-left * scale))
                .top(px(-top * scale))
                .w(px(image[0] * scale))
                .h(px(image[1] * scale));
            let (width, height) = (px(width * scale), px(height * scale));
            Some(div().absolute().left((px(SHAPE) - width) / 2.).top((px(SHAPE) - height) / 2.).w(width).h(height).overflow_hidden().child(whole))
        });
        let points = sets.points();
        let closed = sets.draft.is_none() || sets.polygons().get(sets.polygon).is_some();
        let others: Vec<Vec<[f32; 2]>> =
            sets.polygons().iter().enumerate().filter(|(index, _)| *index != sets.polygon).map(|(_, polygon)| polygon.points.clone()).collect();
        let entity = cx.entity();
        div()
            .relative()
            .flex_none()
            .size(px(SHAPE))
            .overflow_hidden()
            .bg(rgb(palette.window))
            .border_1()
            .border_color(rgb(palette.border))
            .cursor_pointer()
            .children(picture)
            .child(
                canvas(
                    move |bounds: Bounds<Pixels>, _, cx: &mut gpui::App| entity.update(cx, |this, _| this.tile_sets.shape = bounds),
                    move |bounds, (), window, _| {
                        let place = |[x, y]: &[f32; 2]| bounds.center() + point(px(x * scale), px(y * scale));
                        for other in &others {
                            polygon(&other.iter().map(place).collect::<Vec<_>>(), rgba(0xffffff40), window);
                        }
                        let points: Vec<_> = points.iter().map(place).collect();
                        if closed && points.len() > 2 {
                            polygon(&points, rgba(0x3fa7ff70), window);
                        }
                        let mut line = PathBuilder::stroke(px(1.5));
                        for (index, at) in points.iter().enumerate() {
                            if index == 0 { line.move_to(*at) } else { line.line_to(*at) }
                        }
                        if closed && points.len() > 2 {
                            line.line_to(points[0]);
                        }
                        if points.len() > 1
                            && let Ok(line) = line.build()
                        {
                            window.paint_path(line, rgb(0x3fa7ff));
                        }
                        for at in &points {
                            window.paint_quad(fill(square(*at, 7.), rgb(0xffffff)).corner_radii(px(3.5)));
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .children(self.point_of("tileset:shape".into(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.press_shape(event.position);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.remove_shape_point(event.position);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let at = this.tile_sets.shape_point(event.position);
                if let (Some(Drag::Point(index)), Some(points)) = (&this.tile_sets.drag, &mut this.tile_sets.draft) {
                    if let Some(point) = points.get_mut(*index) {
                        *point = at;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_shape))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_shape))
    }

    /// The point of the polygon under the pointer.
    fn near(&self, at: Point<Pixels>) -> Option<usize> {
        self.tile_sets.points().iter().position(|place| {
            let from = self.tile_sets.shape_place(*place) - at;
            f32::from(from.x).hypot(f32::from(from.y)) <= NEAR
        })
    }

    fn press_shape(&mut self, at: Point<Pixels>) {
        let near = self.near(at);
        let sets = &mut self.tile_sets;
        if sets.set.as_ref().is_none_or(|set| set.physics.is_empty()) || sets.first().is_none() || !sets.editable() {
            self.status = "Choisissez une tuile et une couche de collision.".into();
            return;
        }
        let (mut points, place) = (sets.points(), sets.shape_point(at));
        let drawn = sets.polygons().get(sets.polygon).is_some();
        if drawn {
            let index = near.unwrap_or_else(|| {
                // A new point goes in the nearest side.
                let sides = (0..points.len()).map(|index| (index, away(place, points[index], points[(index + 1) % points.len()])));
                let index = sides.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(points.len(), |(index, _)| index + 1);
                points.insert(index, place);
                index
            });
            sets.draft = Some(points);
            sets.drag = Some(Drag::Point(index));
        } else if near == Some(0) && points.len() > 2 {
            self.write_polygon(points);
        } else if near.is_none() {
            points.push(place);
            sets.draft = Some(points);
            self.status = "Cliquez sur le premier point pour fermer le polygone.".into();
        }
    }

    fn remove_shape_point(&mut self, at: Point<Pixels>) {
        let Some(index) = self.near(at) else { return };
        let mut points = self.tile_sets.points();
        points.remove(index);
        if self.tile_sets.polygons().get(self.tile_sets.polygon).is_none() {
            self.tile_sets.draft = Some(points);
        } else {
            // Two points hold no surface.
            self.write_polygon(if points.len() < 3 { Vec::new() } else { points });
        }
    }

    fn release_shape(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.tile_sets.drag, Some(Drag::Point(_))) {
            self.tile_sets.drag = None;
            let points = self.tile_sets.points();
            if self.tile_sets.polygons().get(self.tile_sets.polygon).is_some_and(|polygon| polygon.points == points) {
                self.tile_sets.draft = None;
            } else {
                self.write_polygon(points);
            }
            cx.notify();
        }
    }

    /// Gives these points to the shown polygon of the chosen tiles. The others follow the first one.
    pub(super) fn write_polygon(&mut self, points: Vec<[f32; 2]>) {
        let polygons = self.tile_sets.with_points(points.clone());
        self.tile_sets.draft = (!points.is_empty()).then_some(points);
        self.change_tiles("polygons", json!({ "index": self.tile_sets.layer, "value": polygons }));
    }

    /// Where a cell of the atlas is, or a terrain bit `away` from its center, for the tests.
    pub(crate) fn tile_set_bit(&self, at: [i64; 2], away: [f32; 2]) -> Point<Pixels> {
        let sets = &self.tile_sets;
        let [x, y, width, height] = sets.atlas().expect("an atlas").area(at, [1, 1]);
        let scale = sets.scale();
        sets.atlas.origin + point(px((x + width * (0.5 + away[0])) * scale), px((y + height * (0.5 + away[1])) * scale))
    }

    pub(crate) fn tile_set_shape(&self, at: [f32; 2]) -> Point<Pixels> {
        self.tile_sets.shape_place(at)
    }
}
