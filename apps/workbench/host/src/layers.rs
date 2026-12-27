//! The layers of a node, such as `collision_mask`: numbered cells under their
//! row, as Godot's inspector draws them, with the names that `project.godot`
//! gives. A click, or a drag over several cells, is one edit.

use crate::inspector::{InputTarget, NumberInput};
use crate::layout::Panel;
use crate::project::PREFIX;
use crate::properties::NodeProperty;
use crate::{Workbench, icons, theme};
use gpui::{Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent, Pixels, Point, canvas, div, prelude::*, px, rgb, rgba};
use serde_json::json;
use std::collections::{HashMap, HashSet};

const CELL: f32 = 18.;
const GAP: f32 = 1.;
/// Between two blocks of cells.
const BLOCK_GAP: f32 = 3.;
/// Room for the arrow that shows the other blocks.
const ARROW: f32 = 14.;
/// The section of `project.godot` with the names.
const SECTION: &str = "layer_names";

#[derive(Default)]
pub struct Layers {
    /// The names the project gives: `3d_physics/layer_1` is "Monde".
    names: HashMap<String, String>,
    /// The properties whose hidden blocks show.
    expanded: HashSet<String>,
    /// The property whose named layers are listed.
    listed: Option<String>,
    grids: HashMap<String, Bounds<Pixels>>,
}

/// How many layers a kind has, and how many cells a line of a block holds.
fn shape(kind: &str) -> (usize, usize) {
    if kind.ends_with("_render") { (20, 5) } else { (32, 4) }
}

fn block_width(group: usize) -> f32 {
    group as f32 * (CELL + GAP) + BLOCK_GAP
}

/// How many blocks fit side by side, and how many there are.
fn blocks(kind: &str, width: f32) -> (usize, usize) {
    let (count, group) = shape(kind);
    let all = count.div_ceil(2 * group);
    let across = |room: f32| ((room + BLOCK_GAP) / block_width(group)).floor().max(1.) as usize;
    (if across(width) >= all { all } else { across(width - ARROW) }, all)
}

/// The corner of a cell.
fn place(index: usize, group: usize, across: usize) -> (f32, f32) {
    let (block, line, column) = (index / (2 * group), index / group % 2, index % group);
    (
        (block % across) as f32 * block_width(group) + column as f32 * (CELL + GAP),
        (block / across) as f32 * (2. * (CELL + GAP) + BLOCK_GAP) + line as f32 * (CELL + GAP),
    )
}

/// The value after a click with Command held: this layer alone, then all the others.
pub(crate) fn solo(value: u32, index: usize) -> u32 {
    let bit = 1 << index;
    if value == bit { !value } else { bit }
}

/// The names in the text of `project.godot`.
fn read_names(text: &str) -> HashMap<String, String> {
    text.lines()
        .skip_while(|line| line.trim() != format!("[{SECTION}]"))
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let name: String = serde_json::from_str(value.trim()).ok()?;
            (!name.is_empty()).then(|| (key.trim().to_owned(), name))
        })
        .collect()
}

fn bits(property: &NodeProperty) -> u32 {
    property.number().unwrap_or_default() as i64 as u32
}

impl Layers {
    fn name(&self, kind: &str, index: usize) -> Option<&String> {
        self.names.get(&format!("{kind}/layer_{}", index + 1))
    }

    /// The cell at a point of the window.
    pub(crate) fn cell_at(&self, property: &str, kind: &str, at: Point<Pixels>) -> Option<usize> {
        let grid = self.grids.get(property)?;
        let (count, group) = shape(kind);
        let (across, all) = blocks(kind, f32::from(grid.size.width));
        let shown = if self.expanded.contains(property) { all } else { across };
        let (x, y) = (f32::from(at.x - grid.origin.x), f32::from(at.y - grid.origin.y));
        (0..count.min(shown * 2 * group)).find(|index| {
            let (left, top) = place(*index, group, across);
            (left..left + CELL).contains(&x) && (top..top + CELL).contains(&y)
        })
    }
}

impl Workbench {
    /// The names and the groups may have changed in Projet, or outside the editor.
    pub(crate) fn read_layer_names(&mut self) {
        if let Ok(text) = std::fs::read_to_string(self.files.root().join("project.godot")) {
            self.layers.names = read_names(&text);
            self.groups.read(&text);
        }
    }

    fn change_layers(&mut self, name: &str, value: u32) {
        if let Err(error) = self.edit_property(name, json!(value)) {
            self.status = error;
        }
    }

    /// Enter in the field of a name. Without a name, the layer is "Calque 3" again.
    pub(crate) fn finish_layer_name(&mut self, group: usize, index: usize, layer: usize, text: &str) -> Result<(), String> {
        let kind = self.property(group, index).map(|property| property.layers.clone()).ok_or("Cette propriété n’existe plus.")?;
        let text = text.trim();
        if text.contains(['/', '\\', ':']) {
            return Err("Un nom de calque ne contient pas / \\ ni :.".into());
        }
        if self.layers.name(&kind, layer).map_or("", String::as_str) == text {
            return Ok(());
        }
        self.edit_setting(&format!("{PREFIX}{SECTION}/{kind}/layer_{}", layer + 1), json!(text))
    }

    /// The cells under the row of a property with layers, and what they open.
    pub(crate) fn layer_grid(&self, group: usize, row: usize, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> Option<Div> {
        if property.layers.is_empty() {
            return None;
        }
        let (name, kind, value) = (property.name.clone(), property.layers.clone(), bits(property));
        let (count, per_line) = shape(&kind);
        let width = self.layers.grids.get(&name).map_or(160., |grid| f32::from(grid.size.width));
        let (across, all) = blocks(&kind, width);
        let expanded = self.layers.expanded.contains(&name);
        let shown = if expanded { all } else { across };
        let (accent, palette) = (theme::get().accent, theme::get());
        let cells: Vec<_> = (0..count.min(shown * 2 * per_line)).map(|index| {
            let (left, top) = place(index, per_line, across);
            let on = value >> index & 1 == 1;
            let label = self.layers.name(&kind, index).cloned().unwrap_or_else(|| format!("Calque {}", index + 1));
            let (toggled, renamed) = (name.clone(), self.layers.name(&kind, index).cloned().unwrap_or_default());
            let shade = |alpha: u32| rgba(accent << 8 | alpha);
            div()
                .id(format!("layer-{name}-{index}"))
                .absolute()
                .left(px(left))
                .top(px(top))
                .size(px(CELL))
                .flex()
                .items_center()
                .justify_center()
                .text_size(theme::text(10.))
                .when(on, |cell| cell.font_weight(FontWeight::SEMIBOLD))
                .text_color(rgb(if on && editable { palette.text } else { palette.muted }))
                .bg(shade(if on { 0x99 } else { 0x33 }))
                .tooltip(theme::hint(format!("{label}\nBit {index}, valeur {}", 1u32 << index)))
                .children(self.property_point(format!("layer:{name}:{}", index + 1), cx))
                .child((index + 1).to_string())
                .when(editable, |cell| {
                    cell.cursor_pointer()
                        .hover(move |style| style.bg(shade(if on { 0xbf } else { 0x59 })))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                // Escape must reach the editor while the pointer drags.
                                window.focus(&this.focus, cx);
                                this.number_input = None;
                                this.press_layer(&toggled, index, crate::keys::command(event.modifiers));
                                cx.notify();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, _, window, cx| {
                                let target = InputTarget::LayerName(group, row, index);
                                this.number_input = Some(NumberInput { target, text: renamed.clone(), select_all: true });
                                this.status = "Entrée pour renommer le calque · Échap pour annuler".into();
                                window.focus(&this.focus, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                })
        }).collect();
        let (entity, measured) = (cx.entity(), name.clone());
        let lines = shown.div_ceil(across) as f32;
        // Without room beside the blocks, the arrow goes under them.
        let beside = across as f32 * block_width(per_line);
        let under = across < all && beside + ARROW - BLOCK_GAP > width;
        let height = lines * (2. * (CELL + GAP) + BLOCK_GAP) - BLOCK_GAP;
        let grid = div()
            .relative()
            .flex_1()
            // The button beside it goes on the next line before it covers a block.
            .min_w(px(block_width(per_line) - BLOCK_GAP - GAP))
            .h(px(if under { height + CELL } else { height }))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let old = entity.update(cx, |this, _| this.layers.grids.insert(measured, bounds));
                        // The first drawing guessed how many blocks fit.
                        if old.is_none_or(|old| old.size.width != bounds.size.width) {
                            cx.defer(move |cx| entity.update(cx, |_, cx| cx.notify()));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(cells)
            .when(across < all, |grid| {
                let (name, (_, top)) = (name.clone(), place(across * 2 * per_line - 1, per_line, across));
                grid.child(
                    div()
                        .id(format!("layers-more-{name}"))
                        .absolute()
                        .left(px(if under { 0. } else { beside }))
                        .top(px(if under { height } else { top }))
                        .size(px(CELL))
                        .cursor_pointer()
                        .text_color(rgb(accent))
                        .tooltip(theme::hint(if expanded { "Montrer moins de calques" } else { "Montrer tous les calques" }))
                        .children(self.property_point(format!("layers-more:{name}"), cx))
                        .child(theme::menu_arrow().text_color(rgb(accent)).with_transformation(gpui::Transformation::rotate(gpui::percentage(if expanded { 0.5 } else { 0. }))))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if !this.layers.expanded.remove(&name) {
                                    this.layers.expanded.insert(name.clone());
                                }
                                cx.notify();
                            }),
                        ),
                )
            });
        let listed = self.layers.listed.as_ref() == Some(&name);
        let list = name.clone();
        let button = theme::icon_action(icons::LIST, true)
            .id(format!("layers-list-{name}"))
            .relative()
            .flex_none()
            .size(theme::tall(18.))
            .tooltip(theme::hint("Calques nommés"))
            .children(self.property_point(format!("layers-list:{name}"), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.layers.listed = if this.layers.listed.as_ref() == Some(&list) { None } else { Some(list.clone()) };
                    cx.notify();
                }),
            );
        let renaming = match self.number_input.as_ref().map(|input| (input.target, input.text.clone())) {
            Some((InputTarget::LayerName(at, line, layer), text)) if (at, line) == (group, row) => Some(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_none().text_size(px(theme::field().1)).text_color(rgb(palette.muted)).child(format!("Nom du calque {}", layer + 1)))
                    .child(self.property_field(InputTarget::LayerName(group, row, layer), "", text, true, format!("layer-name:{name}"), cx)),
            ),
            _ => None,
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().flex().flex_wrap().items_start().gap_1().child(grid).child(button))
                .children(renaming)
                .children(listed.then(|| self.layer_list(&name, &kind, value, editable, cx))),
        )
    }

    /// The layers with a name, each with its mark, and the way to their settings.
    fn layer_list(&self, name: &str, kind: &str, value: u32, editable: bool, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let line = |id: String, cx: &mut Context<Self>| {
            div().id(id.clone()).relative().flex().items_center().gap_1().px_1().h(theme::tall(20.)).rounded(crate::theme::small()).children(self.property_point(id, cx))
        };
        let named: Vec<_> = (0..shape(kind).0).filter_map(|index| Some((index, self.layers.name(kind, index)?.clone()))).collect();
        let empty = named.is_empty().then(|| div().px_1().text_color(rgb(palette.disabled)).child("Aucun calque nommé"));
        let category = format!("{SECTION}/{kind}");
        div()
            .flex()
            .flex_col()
            .p_1()
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.field))
            .text_size(px(theme::field().1))
            .children(empty)
            .children(named.into_iter().map(|(index, label)| {
                let name = name.to_owned();
                line(format!("layer-named:{name}:{}", index + 1), cx)
                    .child(div().flex_none().w(px(14.)).when(value >> index & 1 == 1, |mark| mark.child(theme::icon("ImportCheck", palette.accent_text).size(px(12.)))))
                    .child(div().min_w_0().truncate().child(label))
                    .when(editable, |line| {
                        line.cursor_pointer().hover(|style| style.bg(rgb(theme::get().control))).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.number_input = None;
                                this.change_layers(&name, value ^ 1 << index);
                                cx.notify();
                            }),
                        )
                    })
            }))
            .child(div().my_1().h(px(1.)).bg(rgb(palette.border)))
            .child(
                line(format!("layers-names:{name}"), cx)
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::get().control)))
                    .child("Modifier les noms des calques…")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.project.show_category(&category);
                            this.reveal_panel(Panel::Project, cx);
                            cx.notify();
                        }),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_follow_the_width() {
        assert_eq!(blocks("3d_physics", 400.), (4, 4), "all of them, without an arrow");
        assert_eq!(blocks("3d_physics", 180.), (2, 4));
        assert_eq!(blocks("3d_render", 150.), (1, 2));
        assert_eq!(blocks("3d_render", 10.), (1, 2), "one block at least");
        // Layer 5 is under layer 1, and layer 9 starts the next block.
        assert_eq!(place(4, 4, 2), (0., CELL + GAP));
        assert_eq!(place(8, 4, 2), (block_width(4), 0.));
        assert_eq!(place(16, 4, 2), (0., 2. * (CELL + GAP) + BLOCK_GAP));
    }

    #[test]
    fn a_point_finds_its_cell() {
        let mut layers = Layers::default();
        layers.grids.insert("mask".into(), Bounds { origin: gpui::point(px(100.), px(50.)), size: gpui::size(px(180.), px(40.)) });
        let at = |x: f32, y: f32| gpui::point(px(100. + x), px(50. + y));
        assert_eq!(layers.cell_at("mask", "3d_physics", at(5., 5.)), Some(0));
        assert_eq!(layers.cell_at("mask", "3d_physics", at(5., 25.)), Some(4));
        assert_eq!(layers.cell_at("mask", "3d_physics", at(5., 46.)), None, "the other blocks are hidden");
        layers.expanded.insert("mask".into());
        assert_eq!(layers.cell_at("mask", "3d_physics", at(5., 46.)), Some(16));
    }

    #[test]
    fn a_layer_alone_then_all_the_others() {
        assert_eq!(solo(0b101, 1), 0b10);
        assert_eq!(solo(0b10, 1), !0b10);
    }

    #[test]
    fn reads_the_names_of_the_project() {
        let text = "[display]\n\n3d_physics/layer_1=\"no\"\n\n[layer_names]\n\n3d_physics/layer_1=\"Monde \\\"dur\\\"\"\n3d_render/layer_2=\"\"\n\n[physics]\n\na/layer_3=\"no\"\n";
        assert_eq!(read_names(text), HashMap::from([("3d_physics/layer_1".to_owned(), "Monde \"dur\"".to_owned())]));
    }
}
