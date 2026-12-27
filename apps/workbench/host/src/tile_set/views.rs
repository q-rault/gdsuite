//! The settings beside the atlas: of the source and the chosen tiles, of the
//! terrains, of the collisions, and of the TileSet's layers.

use super::{Data, Field, Number, Set, Tile, View, layers_text};
use crate::inspector::InputTarget;
use crate::{Workbench, icons, theme};
use gpui::{AnyElement, Context, Div, div, prelude::*, px, rgb};
use serde_json::{Value, json};

const SHAPES: [&str; 4] = ["Carré", "Isométrique", "Carré décalé", "Hexagone"];
const MODES: [&str; 3] = ["Coins et côtés", "Coins", "Côtés"];
/// The types a value of a tile often has, with Godot's numbers.
const KINDS: [(i64, &str); 5] = [(4, "Texte"), (2, "Entier"), (3, "Nombre"), (1, "Oui ou non"), (20, "Couleur")];

fn title(text: impl Into<gpui::SharedString>) -> Div {
    div().flex_none().pt_1().font_weight(gpui::FontWeight::SEMIBOLD).child(text.into())
}

fn note(text: impl Into<gpui::SharedString>) -> Div {
    div().flex_none().text_color(rgb(theme::get().muted)).child(crate::keys::label(text))
}

/// A name on the left, its fields on the right.
fn line(label: &str) -> Div {
    div().flex().flex_none().items_center().gap_1().min_h(theme::tall(22.)).child(div().w(px(104.)).flex_none().truncate().text_color(rgb(theme::get().muted)).child(label.to_owned()))
}

/// A color without its opacity when it is full.
fn opaque(color: &str) -> &str {
    if color.len() == 8 { color.strip_suffix("ff").unwrap_or(color) } else { color }
}

/// 2 rather than 2.0, and no noise after the third decimal.
fn short(value: f64) -> String {
    ((value * 1e3).round() / 1e3).to_string()
}

impl Workbench {
    fn tile_field(&self, field: Field, label: &'static str, value: String, cx: &mut Context<Self>) -> Div {
        self.property_field(InputTarget::TileSet(field), label, value, self.tile_sets.editable(), format!("tileset:{field:?}"), cx)
    }

    /// Two whole numbers, for a size or a place.
    fn tile_pair(&self, label: &str, value: [i64; 2], field: fn(usize) -> Field, cx: &mut Context<Self>) -> Div {
        line(label).child(self.tile_field(field(0), "x", value[0].to_string(), cx)).child(self.tile_field(field(1), "y", value[1].to_string(), cx))
    }

    /// A button that asks for one change.
    fn tile_change(&self, label: &str, point: &str, active: bool, change: Value, cx: &mut Context<Self>) -> Div {
        self.tile_button(label.to_owned(), format!("tileset:{point}"), active, cx, move |this| this.change_tile_set(change.clone()))
    }

    fn remove_layer(&self, layer: &'static str, group: usize, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.tile_icon(icons::REMOVE, "Retirer", format!("tileset:remove:{layer}:{group}:{index}"), cx, move |this| {
            this.change_tile_set(json!({ "op": "layer_remove", "layer": layer, "set": group, "index": index }));
        })
    }

    pub(super) fn tile_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(set) = &self.tile_sets.set else { return Vec::new() };
        match self.tile_sets.view {
            View::Tiles => self.tiles_view(set, cx),
            View::Terrains => self.terrains_view(set, cx),
            View::Collisions => self.collisions_view(set, cx),
            View::Layers => self.layers_view(set, cx),
        }
    }

    fn tiles_view(&self, set: &Set, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sets = &self.tile_sets;
        let Some((source, atlas)) = sets.shown().and_then(|source| Some((source.id, source.atlas.as_ref()?))) else { return Vec::new() };
        let mut rows = Vec::new();
        if let Some((tile, data)) = sets.first() {
            rows.extend(self.tile_rows(set, tile, data, cx));
        } else {
            rows.push(note("Cliquez sur une tuile pour la modifier, ou sur une case vide pour en créer une. ⇧ fait une seule grande tuile.").into_any_element());
        }
        rows.push(title("Image").into_any_element());
        rows.push(self.tile_pair("Taille des tuiles", atlas.region, Field::Region, cx).into_any_element());
        rows.push(self.tile_pair("Marges", atlas.margins, Field::Margins, cx).into_any_element());
        rows.push(self.tile_pair("Espacement", atlas.separation, Field::Separation, cx).into_any_element());
        rows.push(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .gap_1()
                .child(self.tile_change("Créer les tuiles visibles", "visible", false, json!({ "op": "tiles_visible", "source": source }), cx))
                .children(atlas.outside.then(|| {
                    self.tile_change("Retirer les tuiles hors de l’image", "outside", false, json!({ "op": "tiles_outside", "source": source }), cx)
                }))
                .into_any_element(),
        );
        rows
    }

    /// What the chosen tiles can change. The values are those of the first one.
    fn tile_rows(&self, set: &Set, tile: &Tile, data: &Data, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sets = &self.tile_sets;
        let count = sets.chosen.len();
        let name = if count > 1 { format!("{count} tuiles") } else { format!("Tuile {}, {}", tile.at[0], tile.at[1]) };
        let numbers = |kind: Number| Field::Tile(kind);
        let version = data.id;
        let mut rows = vec![
            title(name).flex().items_center().justify_between().child(self.tile_icon(icons::REMOVE, "Supprimer les tuiles choisies", "tileset:tile:remove".into(), cx, |this| {
                this.change_tiles("tile_remove", json!({}));
            })).into_any_element(),
        ];
        let versions = (count == 1).then(|| {
            line("Version")
                .flex_wrap()
                .children(tile.versions.iter().map(|other| {
                    let id = other.id;
                    let label = if id == 0 { "Base".to_owned() } else { id.to_string() };
                    self.tile_button(label, format!("tileset:version:{id}"), id == version, cx, move |this| {
                        this.tile_sets.chosen.truncate(1);
                        this.tile_sets.chosen[0][2] = id;
                    })
                }))
                .child(self.tile_button("+", "tileset:version:add".into(), false, cx, |this| this.change_tiles("alternative_add", json!({}))))
        });
        rows.extend(versions.map(IntoElement::into_any_element));
        let turn = |label: &'static str, property: &'static str, on: bool, cx: &mut Context<Self>| {
            self.tile_button(label, format!("tileset:{property}"), on, cx, move |this| this.change_tiles("tile_set", json!({ "property": property, "value": !on })))
        };
        // Godot turns only the versions: the base stays as the image has it.
        if version != 0 {
            rows.push(
                line("Orientation")
                    .child(turn("↔", "flip_h", data.flip_h, cx))
                    .child(turn("↕", "flip_v", data.flip_v, cx))
                    .child(turn("⤢", "transpose", data.transpose, cx))
                    .into_any_element(),
            );
        }
        rows.push(line("Couleur").child(self.tile_field(Field::Modulate, "", format!("#{}", opaque(&data.modulate).to_uppercase()), cx)).into_any_element());
        rows.push(self.tile_pair("Décalage", data.texture_origin, |axis| Field::Tile(Number::TextureOrigin(axis)), cx).into_any_element());
        for (label, kind, value) in [
            ("Profondeur (z)", Number::ZIndex, data.z_index.to_string()),
            ("Origine du tri y", Number::YSortOrigin, data.y_sort_origin.to_string()),
            ("Probabilité", Number::Probability, short(data.probability)),
        ] {
            rows.push(line(label).child(self.tile_field(numbers(kind), "", value, cx)).into_any_element());
        }
        for (index, (layer, value)) in set.custom_data.iter().zip(&data.custom_data).enumerate() {
            rows.push(line(&layer.name).child(self.tile_field(Field::CustomData(index), "", value.clone(), cx)).into_any_element());
        }
        let animation = &tile.animation;
        rows.push(title("Animation").into_any_element());
        rows.push(
            line("Images")
                .child(self.tile_field(numbers(Number::Frames), "", animation.frames.to_string(), cx))
                .child(self.tile_field(numbers(Number::Columns), "colonnes", animation.columns.to_string(), cx))
                .into_any_element(),
        );
        if animation.frames > 1 {
            rows.push(self.tile_pair("Écart des images", animation.separation, |axis| Field::Tile(Number::FrameSeparation(axis)), cx).into_any_element());
            rows.push(
                line("Durée")
                    .child(self.tile_field(numbers(Number::Duration), "s", short(animation.duration), cx))
                    .child(self.tile_field(numbers(Number::Speed), "vitesse", short(animation.speed), cx))
                    .into_any_element(),
            );
            let random = animation.mode == 1;
            rows.push(
                line("Départ")
                    .child(self.tile_button(if random { "Au hasard" } else { "Ensemble" }, "tileset:animation:mode".into(), random, cx, move |this| {
                        this.change_tiles("animation", json!({ "property": "mode", "value": i64::from(!random) }));
                    }))
                    .into_any_element(),
            );
        }
        rows
    }

    fn terrains_view(&self, set: &Set, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (shown, chosen) = self.tile_sets.terrain;
        let mut rows = Vec::new();
        if !set.terrain_sets.is_empty() {
            let erasing = self.tile_sets.erasing;
            rows.push(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .child(note("Peignez le centre et les bords des tuiles. Le clic droit efface.").flex_1().min_w_0())
                    .child(
                        theme::icon_control(icons::ERASER, erasing).size(theme::tall(24.)).relative().children(self.property_point("tileset:erase".into(), cx)).on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.tile_sets.erasing = !this.tile_sets.erasing;
                                cx.notify();
                            }),
                        ),
                    )
                    .into_any_element(),
            );
        }
        for (group, terrains) in set.terrain_sets.iter().enumerate() {
            let mode = terrains.mode.clamp(0, 2);
            let next = json!({ "op": "set", "property": format!("terrain_set_{group}/mode"), "value": (mode + 1) % 3 });
            rows.push(
                title(format!("Groupe {}", group + 1))
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1())
                    .child(self.tile_change(MODES[mode as usize], &format!("mode:{group}"), false, next, cx))
                    .child(self.remove_layer("terrain_set", 0, group, cx))
                    .into_any_element(),
            );
            for (index, terrain) in terrains.terrains.iter().enumerate() {
                let active = (shown, chosen) == (group, index);
                let color = u32::from_str_radix(&terrain.color, 16).unwrap_or(0xffffff);
                rows.push(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .p(px(2.))
                        .rounded(crate::theme::small())
                        .when(active, |row| row.bg(rgb(theme::get().selected)))
                        .child(
                            div()
                                .relative()
                                .size(theme::tall(18.))
                                .flex_none()
                                .rounded(crate::theme::small())
                                .border_1()
                                .border_color(rgb(theme::get().border))
                                .bg(rgb(color))
                                .cursor_pointer()
                                .children(self.property_point(format!("tileset:terrain:{group}:{index}"), cx))
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.tile_sets.terrain = (group, index);
                                        this.tile_sets.erasing = false;
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(self.tile_field(Field::TerrainName(group, index), "", terrain.name.clone(), cx))
                        .child(self.tile_field(Field::TerrainColor(group, index), "", format!("#{}", terrain.color.to_uppercase()), cx).max_w(px(64.)))
                        .child(self.remove_layer("terrain", group, index, cx))
                        .into_any_element(),
                );
            }
            let add = json!({ "op": "layer_add", "layer": "terrain", "set": group });
            rows.push(div().flex().flex_none().child(self.tile_change("Ajouter un terrain", &format!("terrain:add:{group}"), false, add, cx)).into_any_element());
        }
        let add = json!({ "op": "layer_add", "layer": "terrain_set" });
        rows.push(div().flex().flex_none().pt_1().child(self.tile_change("Ajouter un groupe de terrains", "terrain_set:add", false, add, cx)).into_any_element());
        rows
    }

    fn collisions_view(&self, set: &Set, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sets = &self.tile_sets;
        let mut rows = Vec::new();
        if set.physics.is_empty() {
            rows.push(note("Une couche de collision est nécessaire.").into_any_element());
            let add = json!({ "op": "layer_add", "layer": "physics" });
            rows.push(div().flex().flex_none().child(self.tile_change("Ajouter une couche de collision", "physics:add", false, add, cx)).into_any_element());
            return rows;
        }
        if set.physics.len() > 1 {
            rows.push(
                line("Couche")
                    .flex_wrap()
                    .children((0..set.physics.len()).map(|index| {
                        self.tile_button((index + 1).to_string(), format!("tileset:physics:{index}"), index == sets.layer, cx, move |this| {
                            (this.tile_sets.layer, this.tile_sets.polygon, this.tile_sets.draft) = (index, 0, None);
                        })
                    }))
                    .into_any_element(),
            );
        }
        if sets.first().is_none() {
            rows.push(note("Choisissez une ou plusieurs tuiles. La même collision va à toutes.").into_any_element());
            return rows;
        }
        rows.push(self.collision_editor(cx).into_any_element());
        rows.push(note("Un clic ajoute un point, un glissement le déplace, un clic droit le retire.").into_any_element());
        let outline = set.outline.clone();
        let polygons = sets.polygons();
        let one_way = polygons.get(sets.polygon).is_some_and(|polygon| polygon.one_way);
        rows.push(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .gap_1()
                .child(self.tile_button("Toute la tuile", "tileset:polygon:full".into(), false, cx, move |this| this.write_polygon(outline.clone())))
                .child(self.tile_button("Vider", "tileset:polygon:clear".into(), false, cx, |this| {
                    this.tile_sets.draft = None;
                    this.tile_sets.polygon = 0;
                    this.change_tiles("polygons", json!({ "index": this.tile_sets.layer, "value": [] }));
                }))
                .children((!polygons.is_empty()).then(|| {
                    self.tile_button("Un seul sens", "tileset:polygon:one_way".into(), one_way, cx, |this| {
                        // The points just moved may still be on their way.
                        let index = this.tile_sets.polygon;
                        let Some(one_way) = this.tile_sets.polygons().get(index).map(|polygon| polygon.one_way) else { return };
                        let mut polygons = this.tile_sets.with_points(this.tile_sets.points());
                        polygons[index]["one_way"] = json!(!one_way);
                        this.change_tiles("polygons", json!({ "index": this.tile_sets.layer, "value": polygons }));
                    })
                }))
                .into_any_element(),
        );
        if !polygons.is_empty() {
            rows.push(
                line("Polygone")
                    .flex_wrap()
                    .children((0..=polygons.len()).map(|index| {
                        let label = if index == polygons.len() { "Nouveau".to_owned() } else { (index + 1).to_string() };
                        self.tile_button(label, format!("tileset:polygon:{index}"), index == sets.polygon, cx, move |this| {
                            (this.tile_sets.polygon, this.tile_sets.draft) = (index, None);
                        })
                    }))
                    .into_any_element(),
            );
        }
        rows
    }

    fn layers_view(&self, set: &Set, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shape = set.shape.clamp(0, 3);
        let heading = |text: &'static str, layer: &'static str, cx: &mut Context<Self>| {
            title(text)
                .flex()
                .items_center()
                .justify_between()
                .child(self.tile_change("Ajouter", &format!("{layer}:add"), false, json!({ "op": "layer_add", "layer": layer }), cx))
                .into_any_element()
        };
        let mut rows = vec![
            title("Cellules").into_any_element(),
            line("Forme")
                .child(self.tile_change(SHAPES[shape as usize], "shape", false, json!({ "op": "set", "property": "tile_shape", "value": (shape + 1) % 4 }), cx))
                .into_any_element(),
            self.tile_pair("Taille", set.size, Field::CellSize, cx).into_any_element(),
            heading("Couches de collision", "physics", cx),
        ];
        for (index, layer) in set.physics.iter().enumerate() {
            rows.push(
                line(&format!("Couche {}", index + 1))
                    .child(self.tile_field(Field::CollisionLayer(index), "est", layers_text(layer.layer), cx))
                    .child(self.tile_field(Field::CollisionMask(index), "voit", layers_text(layer.mask), cx))
                    .child(self.remove_layer("physics", 0, index, cx))
                    .into_any_element(),
            );
        }
        rows.push(heading("Données des tuiles", "custom_data", cx));
        for (index, layer) in set.custom_data.iter().enumerate() {
            let place = KINDS.iter().position(|kind| kind.0 == layer.kind);
            let next = KINDS[place.map_or(0, |place| (place + 1) % KINDS.len())].0;
            let label = place.map_or("Autre type", |place| KINDS[place].1);
            rows.push(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .child(self.tile_field(Field::CustomName(index), "", layer.name.clone(), cx))
                    .child(self.tile_change(label, &format!("type:{index}"), false, json!({ "op": "set", "property": format!("custom_data_layer_{index}/type"), "value": next }), cx))
                    .child(self.remove_layer("custom_data", 0, index, cx))
                    .into_any_element(),
            );
        }
        if set.occlusion + set.navigation > 0 {
            rows.push(note(format!("{} couche(s) d’ombre et {} de navigation, à modifier dans Godot.", set.occlusion, set.navigation)).into_any_element());
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_colors_and_numbers_shortly() {
        assert_eq!([opaque("ffffffff"), opaque("00ff00ff"), opaque("ffffff80"), opaque("0000ff")], ["ffffff", "00ff00", "ffffff80", "0000ff"]);
        assert_eq!([short(2.), short(0.1 + 0.2)], ["2", "0.3"]);
    }
}
