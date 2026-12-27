//! The gradient and curve editors of the inspector, under an open `Gradient` or
//! `Curve` resource. A click adds a point, a drag moves it, a right click
//! removes it, as in Godot. A drag shows here and on the live scene while it
//! lasts, then Godot writes the points as one edit.

use crate::animation::curves::{marker, stroke};
use crate::properties::NodeProperty;
use crate::{Workbench, theme};
use gpui::{
    Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, Window, canvas, div, fill, point,
    prelude::*, px, rgb, size,
};
use serde::Deserialize;
use std::collections::HashMap;

/// The last name of an edit that gives every point, as `ramps.gd` names it.
const POINTS: &str = "ramp";
/// How close to a point a click must land, in pixels.
const HIT: f32 = 8.;
/// Room around the drawing, so that a point at its edge can be grabbed.
const MARGIN: f32 = 10.;
/// The length of a tangent's handle, in pixels.
const TANGENT: f32 = 32.;
const GRADIENT_HEIGHT: f32 = 44.;
const CURVE_HEIGHT: f32 = 132.;
/// Two points never share an offset: Godot keeps them this far apart.
const APART: f64 = 0.00001;
/// Godot's grid while Control or Command is held: ten steps.
const SNAP: f64 = 10.;
const LINEAR: f64 = 1.;

/// Offset, red, green, blue, alpha.
type Stop = [f64; 5];
/// Offset, value, left tangent, right tangent, left mode, right mode.
type Knot = [f64; 6];

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ramp {
    /// `mode` is linear, constant or cubic; `space` is sRGB, linear sRGB or Oklab.
    Gradient { points: Vec<Stop>, mode: i64, space: i64 },
    /// `limits` holds the first and last offsets, then the lowest and highest values.
    Curve { points: Vec<Knot>, limits: [f64; 4] },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Part {
    Point,
    Left,
    Right,
}

struct Drag {
    /// The gradient or curve being edited, by its chained name.
    name: String,
    original: Ramp,
    point: usize,
    part: Part,
    start: (f32, f32),
    moved: bool,
    /// The point is new: releasing the button without a move adds it.
    added: bool,
}

#[derive(Default)]
pub struct Ramps {
    /// The point whose fields the inspector shows.
    selected: Option<(String, usize)>,
    drag: Option<Drag>,
    /// The ramp as the drag leaves it, shown until Godot lists the node again.
    shown: Option<(String, Ramp)>,
    bounds: HashMap<String, Bounds<Pixels>>,
}

impl Ramps {
    /// Godot answered: the inspector shows what the resource holds.
    pub fn settle(&mut self) {
        if self.drag.is_none() {
            self.shown = None;
        }
    }

    /// Whether the inspector shows this row: a point's fields show while the point is selected.
    pub fn shows(&self, name: &str) -> bool {
        let Some((owner, last)) = name.rsplit_once('›') else { return true };
        let Some(index) = last.strip_prefix("point_").and_then(|rest| rest.split_once('/')).and_then(|(index, _)| index.parse::<usize>().ok()) else {
            return true;
        };
        self.selected.as_ref().is_some_and(|(name, point)| name == owner && *point == index)
    }
}

/// An sRGB color in the space a gradient mixes colors in.
fn to_space([r, g, b, a]: [f64; 4], space: i64) -> [f64; 4] {
    if space == 0 {
        return [r, g, b, a];
    }
    let [r, g, b] = [r, g, b].map(|c| if c < 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
    if space == 1 {
        return [r, g, b, a];
    }
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
        a,
    ]
}

fn from_space(color: [f64; 4], space: i64) -> [f64; 4] {
    if space == 0 {
        return color;
    }
    let [x, y, z, a] = color;
    let [r, g, b] = if space == 1 {
        [x, y, z]
    } else {
        let l = (x + 0.3963377774 * y + 0.2158037573 * z).powi(3);
        let m = (x - 0.1055613458 * y - 0.0638541728 * z).powi(3);
        let s = (x - 0.0894841775 * y - 1.2914855480 * z).powi(3);
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        ]
    };
    let [r, g, b] = [r, g, b].map(|c| if c < 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1. / 2.4) - 0.055 });
    [r, g, b, a]
}

/// The color of a gradient at an offset, as Godot mixes it.
fn gradient_color(points: &[Stop], mode: i64, space: i64, offset: f64) -> [f64; 4] {
    let mut points = points.to_vec();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let color = |index: usize| -> [f64; 4] { [points[index][1], points[index][2], points[index][3], points[index][4]] };
    if points.is_empty() {
        return [0., 0., 0., 1.];
    }
    let after = points.partition_point(|point| point[0] <= offset);
    if after == 0 {
        return color(0);
    }
    if after == points.len() || mode == 1 {
        return color(after - 1);
    }
    let first = after - 1;
    let weight = (offset - points[first][0]) / (points[after][0] - points[first][0]);
    let (from, to) = (to_space(color(first), space), to_space(color(after), space));
    let mixed = if mode == 2 {
        let before = to_space(color(first.saturating_sub(1)), space);
        let next = to_space(color((after + 1).min(points.len() - 1)), space);
        std::array::from_fn(|c| {
            let (p0, p1, p2, p3) = (before[c], from[c], to[c], next[c]);
            0.5 * (2. * p1
                + (p2 - p0) * weight
                + (2. * p0 - 5. * p1 + 4. * p2 - p3) * weight.powi(2)
                + (3. * p1 - p0 - 3. * p2 + p3) * weight.powi(3))
        })
    } else {
        std::array::from_fn(|c| from[c] + (to[c] - from[c]) * weight)
    };
    from_space(mixed, space)
}

/// The value of a curve at an offset, as Godot samples it.
fn curve_value(points: &[Knot], x: f64) -> f64 {
    let after = points.partition_point(|point| point[0] <= x);
    if after == 0 || after == points.len() {
        return points.get(after.saturating_sub(1)).map_or(0., |point| point[1]);
    }
    let (a, b) = (points[after - 1], points[after]);
    let width = b[0] - a[0];
    let (t, third) = ((x - a[0]) / width, width / 3.);
    let (p1, p2) = (a[1] + third * a[3], b[1] - third * b[2]);
    let r = 1. - t;
    r * r * r * a[1] + 3. * r * r * t * p1 + 3. * r * t * t * p2 + t * t * t * b[1]
}

/// The linear tangents follow the points, as Godot updates them.
fn straighten(points: &mut [Knot]) {
    for index in 1..points.len() {
        let (a, b) = (points[index - 1], points[index]);
        let slope = (b[1] - a[1]) / (b[0] - a[0]);
        if a[5] == LINEAR {
            points[index - 1][3] = slope;
        }
        if b[4] == LINEAR {
            points[index][2] = slope;
        }
    }
}

/// The offset nearest to `wanted` that no point has.
fn free_offset(taken: &[f64], wanted: f64, min: f64, max: f64) -> f64 {
    let mut step = if wanted >= max { -APART } else { APART };
    let mut offset = wanted.clamp(min, max);
    while taken.iter().any(|other| (other - offset).abs() < APART * 0.5) {
        offset += step;
        if offset > max {
            step = -APART;
            offset = max;
        } else if offset < min {
            step = APART;
            offset = min;
        }
    }
    offset
}

impl Ramp {
    fn len(&self) -> usize {
        match self {
            Self::Gradient { points, .. } => points.len(),
            Self::Curve { points, .. } => points.len(),
        }
    }

    fn height(&self) -> f32 {
        if matches!(self, Self::Gradient { .. }) { GRADIENT_HEIGHT } else { CURVE_HEIGHT }
    }

    fn json(&self) -> serde_json::Value {
        match self {
            Self::Gradient { points, .. } => serde_json::json!(points),
            Self::Curve { points, .. } => serde_json::json!(points),
        }
    }

    /// The first and last offsets, then the lowest and highest values.
    fn limits(&self) -> [f64; 4] {
        match self {
            Self::Gradient { .. } => [0., 1., 0., 1.],
            Self::Curve { limits, .. } => *limits,
        }
    }

    fn offsets(&self) -> Vec<f64> {
        match self {
            Self::Gradient { points, .. } => points.iter().map(|point| point[0]).collect(),
            Self::Curve { points, .. } => points.iter().map(|point| point[0]).collect(),
        }
    }

    fn pixel(&self, area: Bounds<Pixels>, (x, y): (f64, f64)) -> (f32, f32) {
        let [left, right, bottom, top] = self.limits();
        let (width, height) = (f32::from(area.size.width) - 2. * MARGIN, f32::from(area.size.height) - 2. * MARGIN);
        (
            f32::from(area.origin.x) + MARGIN + ((x - left) / (right - left)) as f32 * width,
            f32::from(area.origin.y) + MARGIN + ((top - y) / (top - bottom)) as f32 * height,
        )
    }

    /// The offset and value under a pixel, inside the limits. With `snap`, on Godot's grid.
    fn at(&self, area: Bounds<Pixels>, (x, y): (f32, f32), snap: bool) -> (f64, f64) {
        let [left, right, bottom, top] = self.limits();
        let (width, height) = (f32::from(area.size.width) - 2. * MARGIN, f32::from(area.size.height) - 2. * MARGIN);
        let mut across = f64::from((x - f32::from(area.origin.x) - MARGIN) / width.max(1.)).clamp(0., 1.);
        let mut up = 1. - f64::from((y - f32::from(area.origin.y) - MARGIN) / height.max(1.)).clamp(0., 1.);
        if snap {
            (across, up) = ((across * SNAP).round() / SNAP, (up * SNAP).round() / SNAP);
        }
        (left + across * (right - left), bottom + up * (top - bottom))
    }

    /// Where a point, or the handle of one of its tangents, is drawn.
    fn place(&self, area: Bounds<Pixels>, index: usize, part: Part) -> (f32, f32) {
        match self {
            // The points of a gradient sit under its colors.
            Self::Gradient { points, .. } => (self.pixel(area, (points[index][0], 0.)).0, f32::from(area.bottom()) - 8.),
            Self::Curve { points, .. } => {
                let knot = points[index];
                let at = self.pixel(area, (knot[0], knot[1]));
                let (side, tangent) = match part {
                    Part::Point => return at,
                    Part::Left => (-1., knot[2]),
                    Part::Right => (1., knot[3]),
                };
                let unit = self.pixel(area, (knot[0] + 1., knot[1] + tangent));
                let (dx, dy) = (unit.0 - at.0, unit.1 - at.1);
                let length = dx.hypot(dy).max(1e-6);
                (at.0 + side * dx / length * TANGENT, at.1 + side * dy / length * TANGENT)
            }
        }
    }

    /// The tangents a point shows: none before the first point or after the last.
    fn tangents(&self, index: usize) -> Vec<Part> {
        match self {
            Self::Gradient { .. } => Vec::new(),
            Self::Curve { points, .. } => {
                [(index > 0, Part::Left), (index + 1 < points.len(), Part::Right)].into_iter().filter(|(shown, _)| *shown).map(|(_, part)| part).collect()
            }
        }
    }

    /// What a click lands on: the selected point's tangents first, then the nearest point.
    fn hit(&self, area: Bounds<Pixels>, selected: Option<usize>, at: (f32, f32)) -> Option<(usize, Part)> {
        let gradient = matches!(self, Self::Gradient { .. });
        // Like Godot, a gradient's point is grabbed anywhere along its height.
        let distance = |to: (f32, f32)| if gradient { (to.0 - at.0).abs() } else { (to.0 - at.0).hypot(to.1 - at.1) };
        if let Some(index) = selected.filter(|index| *index < self.len())
            && let Some(part) = self.tangents(index).into_iter().find(|part| distance(self.place(area, index, *part)) <= HIT)
        {
            return Some((index, part));
        }
        (0..self.len())
            .map(|index| (index, distance(self.place(area, index, Part::Point))))
            .filter(|(_, distance)| *distance <= HIT)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| (index, Part::Point))
    }

    /// Adds a point. A gradient's takes the color already there; a curve's is flat.
    fn add(&mut self, (x, y): (f64, f64)) -> usize {
        let [left, right, ..] = self.limits();
        let offset = free_offset(&self.offsets(), x, left, right);
        match self {
            Self::Gradient { points, mode, space } => {
                let [r, g, b, a] = gradient_color(points, *mode, *space, offset);
                points.push([offset, r, g, b, a]);
            }
            Self::Curve { points, .. } => points.push([offset, y, 0., 0., 0., 0.]),
        }
        self.sort(self.len() - 1)
    }

    /// Moves a point, past the others if need be, and tells its new index.
    fn move_to(&mut self, index: usize, (x, y): (f64, f64)) -> usize {
        let [left, right, ..] = self.limits();
        let mut taken = self.offsets();
        taken.remove(index);
        let offset = free_offset(&taken, x, left, right);
        match self {
            Self::Gradient { points, .. } => points[index][0] = offset,
            Self::Curve { points, .. } => (points[index][0], points[index][1]) = (offset, y),
        }
        self.sort(index)
    }

    /// Puts the points in order, and tells where the one at `index` went.
    fn sort(&mut self, index: usize) -> usize {
        let offset = self.offsets()[index];
        match self {
            Self::Gradient { points, .. } => points.sort_by(|a, b| a[0].total_cmp(&b[0])),
            Self::Curve { points, .. } => {
                points.sort_by(|a, b| a[0].total_cmp(&b[0]));
                straighten(points);
            }
        }
        self.offsets().iter().position(|other| *other == offset).unwrap_or(index)
    }

    /// A gradient keeps at least one point, as in Godot.
    fn remove(&mut self, index: usize) -> bool {
        match self {
            Self::Gradient { points, .. } if points.len() > 1 => {
                points.remove(index);
            }
            Self::Gradient { .. } => return false,
            Self::Curve { points, .. } => {
                points.remove(index);
                straighten(points);
            }
        }
        true
    }

    /// Turns a tangent towards a pixel. The other one follows, unless it is linear or `alone`.
    fn turn(&mut self, area: Bounds<Pixels>, index: usize, part: Part, at: (f32, f32), alone: bool) {
        let from = self.place(area, index, Part::Point);
        let shown = self.tangents(index);
        let [left, right, bottom, top] = self.limits();
        let Self::Curve { points, .. } = self else { return };
        let (width, height) = (f32::from(area.size.width) - 2. * MARGIN, f32::from(area.size.height) - 2. * MARGIN);
        let dx = f64::from(at.0 - from.0) / f64::from(width) * (right - left);
        let dy = f64::from(from.1 - at.1) / f64::from(height) * (top - bottom);
        // A handle stays on its side of the point.
        let dx = if part == Part::Left { dx.min(-APART) } else { dx.max(APART) };
        let tangent = dy / dx;
        let knot = &mut points[index];
        let (this, other, other_part) = if part == Part::Left { (2, 3, Part::Right) } else { (3, 2, Part::Left) };
        knot[this] = tangent;
        // A dragged tangent is free, as in Godot. The modes come two after the tangents.
        knot[this + 2] = 0.;
        if !alone && shown.contains(&other_part) && knot[other + 2] != LINEAR {
            knot[other] = tangent;
        }
    }

    /// Makes a tangent linear, or free again.
    fn toggle_linear(&mut self, index: usize, part: Part) {
        let Self::Curve { points, .. } = self else { return };
        let mode = if part == Part::Left { 4 } else { 5 };
        points[index][mode] = if points[index][mode] == LINEAR { 0. } else { LINEAR };
        straighten(points);
    }

    /// The same gradient, the other way round.
    fn reversed(&self) -> Self {
        let mut reversed = self.clone();
        if let Self::Gradient { points, .. } = &mut reversed {
            for point in points.iter_mut() {
                point[0] = 1. - point[0];
            }
            points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        reversed
    }

    /// Godot's curve presets, by their place in its menu.
    fn preset(&self, preset: usize) -> Self {
        let [left, right, bottom, top] = self.limits();
        let slope = (top - bottom) / (right - left) * 1.4;
        let middle = (top + bottom) / 2.;
        let mut points = match preset {
            0 => vec![[left, middle, 0., 0., 0., LINEAR], [right, middle, 0., 0., LINEAR, 0.]],
            1 => vec![[left, bottom, 0., 0., 0., LINEAR], [right, top, 0., 0., LINEAR, 0.]],
            2 => vec![[left, bottom, 0., 0., 0., 0.], [right, top, slope, 0., 0., 0.]],
            3 => vec![[left, bottom, 0., slope, 0., 0.], [right, top, 0., 0., 0., 0.]],
            _ => vec![[left, bottom, 0., 0., 0., 0.], [right, top, 0., 0., 0., 0.]],
        };
        straighten(&mut points);
        Self::Curve { points, limits: self.limits() }
    }
}

const PRESETS: [&str; 5] = ["Constante", "Linéaire", "Départ doux", "Arrivée douce", "Lissée"];

fn from_point(at: Point<Pixels>) -> (f32, f32) {
    (f32::from(at.x), f32::from(at.y))
}

impl Workbench {
    fn ramp_named(&self, name: &str) -> Option<Ramp> {
        if let Some((shown, ramp)) = &self.ramps.shown
            && shown == name
        {
            return Some(ramp.clone());
        }
        self.find_property(name).and_then(|property| property.ramp.clone())
    }

    /// Writes every point of a gradient or a curve, as one history entry.
    fn set_ramp(&mut self, name: &str, ramp: Ramp) {
        match self.edit_property(&format!("{name}›{POINTS}"), ramp.json()) {
            Ok(()) => self.ramps.shown = Some((name.to_owned(), ramp)),
            Err(error) => {
                self.ramps.shown = None;
                self.end_live();
                self.status = error;
            }
        }
    }

    fn ramp_mouse_down(&mut self, name: &str, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(area), Some(mut ramp)) = (self.ramps.bounds.get(name).copied(), self.ramp_named(name)) else { return };
        let at = from_point(event.position);
        let selected = self.ramps.selected.as_ref().filter(|(selected, _)| selected == name).map(|(_, point)| *point);
        let hit = ramp.hit(area, selected, at);
        // Escape must reach the editor while the pointer drags.
        window.focus(&self.focus, cx);
        self.number_input = None;
        if self.busy() || self.properties.pending_edit.is_some() || self.ramps.drag.is_some() {
            return;
        }
        let snap = event.modifiers.control || event.modifiers.platform;
        let (point, part, added) = match hit {
            Some((point, part)) => (point, part, false),
            None => (ramp.add(ramp.at(area, at, snap)), Part::Point, true),
        };
        self.ramps.selected = Some((name.to_owned(), point));
        self.ramps.shown = added.then(|| (name.to_owned(), ramp.clone()));
        self.ramps.drag = Some(Drag { name: name.to_owned(), original: ramp, point, part, start: at, moved: false, added });
    }

    fn ramp_mouse_move(&mut self, name: &str, event: &MouseMoveEvent) -> bool {
        let Some(area) = self.ramps.bounds.get(name).copied() else { return false };
        let Some(drag) = self.ramps.drag.as_mut().filter(|drag| drag.name == name) else { return false };
        if event.pressed_button != Some(MouseButton::Left) {
            return self.cancel_ramp_drag();
        }
        let at = from_point(event.position);
        drag.moved |= (at.0 - drag.start.0).hypot(at.1 - drag.start.1) > 2.;
        if !drag.moved {
            return false;
        }
        let mut ramp = drag.original.clone();
        let mut index = drag.point;
        match drag.part {
            Part::Point => {
                let mut to = ramp.at(area, at, event.modifiers.control || event.modifiers.platform);
                // Shift keeps the move on one axis, whichever is larger.
                if event.modifiers.shift
                    && let Ramp::Curve { points, .. } = &ramp
                {
                    if (at.0 - drag.start.0).abs() > (at.1 - drag.start.1).abs() {
                        to.1 = points[index][1];
                    } else {
                        to.0 = points[index][0];
                    }
                }
                index = ramp.move_to(index, to);
            }
            part => ramp.turn(area, index, part, at, event.modifiers.shift),
        }
        self.show_live(&format!("{name}›{POINTS}"), &ramp.json());
        self.ramps.selected = Some((name.to_owned(), index));
        self.ramps.shown = Some((name.to_owned(), ramp));
        true
    }

    fn ramp_mouse_up(&mut self, name: &str) -> bool {
        if self.ramps.drag.as_ref().is_none_or(|drag| drag.name != name) {
            return false;
        }
        let drag = self.ramps.drag.take().unwrap();
        if let Some((_, ramp)) = self.ramps.shown.take().filter(|_| drag.moved || drag.added) {
            self.set_ramp(name, ramp);
        }
        true
    }

    /// Escape leaves the gradient or the curve as it was.
    pub(crate) fn cancel_ramp_drag(&mut self) -> bool {
        let Some(drag) = self.ramps.drag.take() else { return false };
        self.end_live();
        self.ramps.shown = None;
        self.ramps.selected = (!drag.added).then_some((drag.name, drag.point));
        self.status = "Déplacement du point annulé.".into();
        true
    }

    /// A right click removes a point, or makes a tangent linear and free again.
    fn ramp_right_click(&mut self, name: &str, event: &MouseDownEvent) {
        if self.cancel_ramp_drag() {
            return;
        }
        let (Some(area), Some(mut ramp)) = (self.ramps.bounds.get(name).copied(), self.ramp_named(name)) else { return };
        let selected = self.ramps.selected.as_ref().filter(|(selected, _)| selected == name).map(|(_, point)| *point);
        match ramp.hit(area, selected, from_point(event.position)) {
            None => self.ramps.selected = None,
            Some((point, Part::Point)) => self.remove_ramp_point(name, point),
            Some((point, part)) => {
                ramp.toggle_linear(point, part);
                self.set_ramp(name, ramp);
            }
        }
    }

    fn remove_ramp_point(&mut self, name: &str, point: usize) {
        let Some(mut ramp) = self.ramp_named(name).filter(|ramp| point < ramp.len()) else { return };
        if !ramp.remove(point) {
            self.status = "Un dégradé garde au moins un point.".into();
            return;
        }
        self.ramps.selected = None;
        self.set_ramp(name, ramp);
    }

    /// The editor under an open gradient or curve: the drawing, then its actions.
    pub(crate) fn ramp_editor(&self, property: &NodeProperty, editable: bool, cx: &mut Context<Self>) -> Option<Div> {
        let name = property.name.clone();
        let ramp = self.ramp_named(&name).filter(|_| property.ramp.is_some())?;
        let selected = self.ramps.selected.as_ref().filter(|(selected, _)| *selected == name).map(|(_, point)| *point).filter(|point| *point < ramp.len());
        let entity = cx.entity();
        let height = ramp.height();
        let drawing = canvas(
            {
                let (entity, name) = (entity.clone(), name.clone());
                move |bounds: Bounds<Pixels>, _, cx: &mut gpui::App| {
                    entity.update(cx, |this, _| this.ramps.bounds.insert(name.clone(), bounds));
                }
            },
            {
                let (ramp, name) = (ramp.clone(), name.clone());
                move |bounds, (), window, _| {
                    paint(bounds, &ramp, selected, window);
                    // A drag goes on outside the drawing.
                    let (moving, moved_name) = (entity.clone(), name.clone());
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.bubble() {
                            moving.update(cx, |this, cx| {
                                if this.ramp_mouse_move(&moved_name, event) {
                                    cx.notify();
                                }
                            });
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase.bubble() && event.button == MouseButton::Left {
                            entity.update(cx, |this, cx| {
                                if this.ramp_mouse_up(&name) {
                                    cx.notify();
                                }
                            });
                        }
                    });
                }
            },
        )
        .size_full();
        let (down, right) = (name.clone(), name.clone());
        let area = div()
            .h(px(height))
            .w_full()
            .rounded(crate::theme::small())
            .overflow_hidden()
            .bg(rgb(theme::get().field))
            .relative()
            .child(drawing)
            .children(self.point_of(format!("ramp:{name}"), cx))
            .when(editable || self.ramps.drag.is_some(), |area| {
                area.cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.ramp_mouse_down(&down, event, window, cx);
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.ramp_right_click(&right, event);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            });
        let mut actions = div().flex().flex_wrap().items_center().gap_1();
        if matches!(ramp, Ramp::Gradient { .. }) {
            let (name, reversed) = (name.clone(), ramp.reversed());
            actions = actions.child(
                theme::icon_action(crate::icons::REVERSE, editable)
                    .id(format!("ramp-reverse-{name}"))
                    .relative()
                    .size(theme::tall(20.))
                    .tooltip(theme::hint("Inverser le dégradé"))
                    .children(self.ramp_point(format!("reverse:{name}"), cx))
                    .when(editable, |button| {
                        button.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.ramps.selected = None;
                                this.set_ramp(&name, reversed.clone());
                                cx.notify();
                            }),
                        )
                    }),
            );
        } else {
            actions = actions.children(PRESETS.iter().enumerate().map(|(index, label)| {
                let (name, preset) = (name.clone(), ramp.preset(index));
                theme::action(*label, editable)
                    .relative()
                    .h(theme::tall(20.))
                    .px_1()
                    .text_size(theme::text(10.))
                    .children(self.ramp_point(format!("preset:{name}:{index}"), cx))
                    .when(editable, |button| {
                        button.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.ramps.selected = None;
                                this.set_ramp(&name, preset.clone());
                                cx.notify();
                            }),
                        )
                    })
            }));
        }
        if let Some(point) = selected {
            let name = name.clone();
            actions = actions.child(
                theme::icon_action(crate::icons::REMOVE, editable)
                    .id(format!("ramp-remove-{name}"))
                    .relative()
                    .size(theme::tall(20.))
                    .tooltip(theme::hint("Supprimer le point · clic droit"))
                    .children(self.point_of(format!("remove:{name}"), cx))
                    .when(editable, |button| {
                        button.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.remove_ramp_point(&name, point);
                                cx.notify();
                            }),
                        )
                    }),
            );
        }
        Some(div().flex().flex_col().gap_1().child(area).child(actions))
    }

    fn ramp_point(&self, name: String, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        (self.modes.session || self.modes.materials || self.modes.sliders).then(|| {
            let entity = cx.entity();
            crate::workspaces::hit_box(move |hitbox, cx| {
                entity.update(cx, |this, _| {
                    let point = this.test.mark(name.clone(), hitbox);
                    this.properties.verify_points.insert(name.clone(), point);
                });
            })
        })
    }

    /// The pixel of an offset and a value, for the tests.
    pub(crate) fn ramp_at(&self, name: &str, at: (f64, f64)) -> Point<Pixels> {
        let (x, y) = self.ramp_named(name).expect("an open ramp").pixel(self.ramps.bounds[name], at);
        point(px(x), px(y))
    }
}

fn paint(area: Bounds<Pixels>, ramp: &Ramp, selected: Option<usize>, window: &mut Window) {
    let quad = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    let (left, top) = from_point(area.origin);
    let (width, height) = (f32::from(area.size.width), f32::from(area.size.height));
    match ramp {
        Ramp::Gradient { points, mode, space } => {
            let (x0, span, tall) = (left + MARGIN, (width - 2. * MARGIN).max(1.), height - 18.);
            // Squares show through the colors that are not opaque.
            if points.iter().any(|point| point[4] < 1.) {
                let side = tall / 4.;
                for column in 0..(span / side).ceil() as usize {
                    for row in 0..4 {
                        let x = column as f32 * side;
                        let color = if (column + row) % 2 == 0 { 0x999999 } else { 0x666666 };
                        window.paint_quad(fill(quad(x0 + x, top + 2. + row as f32 * side, side.min(span - x), side), rgb(color)));
                    }
                }
            }
            let mut x = 0.;
            while x < span {
                let color = gradient_color(points, *mode, *space, f64::from((x + 0.5) / span));
                window.paint_quad(fill(quad(x0 + x, top + 2., 1f32.min(span - x), tall), rgba(color)));
                x += 1.;
            }
            for (index, stop) in points.iter().enumerate() {
                let (x, y) = ramp.place(area, index, Part::Point);
                let active = selected == Some(index);
                window.paint_quad(fill(quad(x - 0.5, top + 2., 1., tall + 4.), rgb(if active { theme::get().accent } else { theme::get().text })));
                let color = (stop[1..4].iter().fold(0u32, |sum, c| sum << 8 | (c.clamp(0., 1.) * 255.).round() as u32)).min(0xFFFFFF);
                marker((x, y), if active { 12. } else { 10. }, false, color, if active { theme::get().accent } else { theme::get().text }, window);
            }
        }
        Ramp::Curve { points, limits: [first, last, bottom, high] } => {
            for step in 0..=4 {
                let (x, _) = ramp.pixel(area, (first + (last - first) * f64::from(step) / 4., *bottom));
                window.paint_quad(fill(quad(x, top, 1., height), rgb(theme::get().divider)));
            }
            for step in 0..=2 {
                let (_, y) = ramp.pixel(area, (*first, bottom + (high - bottom) * f64::from(step) / 2.));
                window.paint_quad(fill(quad(left, y, width, 1.), rgb(theme::get().divider)));
            }
            let samples = ((width - 2. * MARGIN) / 2.).max(8.) as usize;
            let line = (0..=samples).map(|index| {
                let x = first + (last - first) * index as f64 / samples as f64;
                ramp.pixel(area, (x, curve_value(points, x)))
            });
            stroke(line, 2., theme::get().warning, window);
            for index in 0..points.len() {
                let at = ramp.place(area, index, Part::Point);
                if selected == Some(index) {
                    for part in ramp.tangents(index) {
                        let tip = ramp.place(area, index, part);
                        stroke([at, tip], 1., theme::get().muted, window);
                        marker(tip, 7., true, theme::get().accent_text, theme::get().field, window);
                    }
                    marker(at, 10., false, theme::get().accent, theme::get().text, window);
                } else {
                    marker(at, 8., false, theme::get().warning, theme::get().field, window);
                }
            }
        }
    }
}

fn rgba([r, g, b, a]: [f64; 4]) -> Rgba {
    let channel = |value: f64| value.clamp(0., 1.) as f32;
    Rgba { r: channel(r), g: channel(g), b: channel(b), a: channel(a) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(points: Vec<Stop>) -> Ramp {
        Ramp::Gradient { points, mode: 0, space: 0 }
    }

    fn curve(points: Vec<Knot>) -> Ramp {
        Ramp::Curve { points, limits: [0., 1., 0., 1.] }
    }

    fn area() -> Bounds<Pixels> {
        Bounds::new(point(px(100.), px(50.)), size(px(220.), px(120.)))
    }

    #[test]
    fn mixes_colors_as_godot_does() {
        let points = [[0., 0., 0., 0., 1.], [1., 1., 1., 1., 1.]];
        let near = |color: [f64; 4], value: f64| color[..3].iter().all(|c| (c - value).abs() < 0.002);
        assert!(near(gradient_color(&points, 0, 0, 0.25), 0.25));
        assert!(near(gradient_color(&points, 1, 0, 0.9), 0.), "constant keeps the color before");
        // Half of the light is brighter than half of the sRGB value.
        assert!(near(gradient_color(&points, 0, 1, 0.5), 0.7354));
        assert!(near(gradient_color(&points, 0, 2, 0.5), 0.3885), "{:?}", gradient_color(&points, 0, 2, 0.5));
        // Two points, cubic: the ends repeat, so the middle stays in the middle.
        assert!(near(gradient_color(&points, 2, 0, 0.5), 0.5));
        assert!(near(gradient_color(&points, 0, 0, -1.), 0.) && near(gradient_color(&points, 0, 0, 2.), 1.));
        let unsorted = [[1., 1., 1., 1., 1.], [0., 0., 0., 0., 1.]];
        assert!(near(gradient_color(&unsorted, 0, 0, 0.25), 0.25));
    }

    #[test]
    fn adds_moves_and_removes_points_in_order() {
        let mut ramp = gradient(vec![[0., 0., 0., 0., 1.], [1., 1., 1., 1., 1.]]);
        assert_eq!(ramp.add((0.5, 0.)), 1);
        let Ramp::Gradient { points, .. } = &ramp else { unreachable!() };
        assert_eq!(points[1], [0.5, 0.5, 0.5, 0.5, 1.]);
        assert_eq!(ramp.move_to(0, (0.75, 0.)), 1, "the point passes its neighbor");
        assert_eq!(ramp.offsets(), [0.5, 0.75, 1.]);
        assert_eq!(ramp.move_to(0, (1., 0.)), 1, "it stops just before the point it lands on");
        assert!(ramp.offsets()[1] < 1.);
        assert!(ramp.remove(0) && ramp.remove(0) && !ramp.remove(0), "one point stays");
        let reversed = gradient(vec![[0., 1., 0., 0., 1.], [0.25, 0., 0., 0., 1.]]).reversed();
        assert_eq!(reversed.offsets(), [0.75, 1.]);
    }

    #[test]
    fn samples_and_straightens_curves_as_godot_does() {
        let smooth = curve(Vec::new()).preset(4);
        let Ramp::Curve { points, .. } = &smooth else { unreachable!() };
        assert!((curve_value(points, 0.5) - 0.5).abs() < 1e-9 && (curve_value(points, 0.25) - 0.15625).abs() < 1e-9);
        assert_eq!((curve_value(points, -1.), curve_value(points, 2.), curve_value(&[], 0.)), (0., 1., 0.));
        let mut line = curve(Vec::new()).preset(1);
        let index = line.add((0.5, 1.));
        line.toggle_linear(index, Part::Left);
        let Ramp::Curve { points, .. } = &line else { unreachable!() };
        // The first point is linear to the right, the new one to the left: both follow the slope.
        assert_eq!((points[0][3], points[1][2], points[1][4]), (2., 2., 1.));
        assert!((curve_value(points, 0.25) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn grabs_points_and_tangents() {
        let mut ramp = curve(vec![[0., 0., 0., 0., 0., 0.], [0.5, 0.5, 0., 0., 0., 0.], [1., 1., 0., 0., 0., 0.]]);
        // 200 pixels across and 100 up, inside the margins.
        assert_eq!(ramp.pixel(area(), (0.5, 0.5)), (210., 110.));
        assert_eq!(ramp.at(area(), (210., 110.), false), (0.5, 0.5));
        assert_eq!(ramp.at(area(), (208., 113.), true), (0.5, 0.5), "on the grid");
        assert_eq!(ramp.hit(area(), None, (213., 108.)), Some((1, Part::Point)));
        assert_eq!(ramp.hit(area(), None, (242., 110.)), None, "tangents show on the selected point only");
        assert_eq!(ramp.hit(area(), Some(1), (242., 110.)), Some((1, Part::Right)));
        assert_eq!(ramp.tangents(0), [Part::Right]);
        ramp.turn(area(), 1, Part::Right, (230., 90.), false);
        let Ramp::Curve { points, .. } = &ramp else { unreachable!() };
        assert!((points[1][3] - 2.).abs() < 1e-6 && points[1][2] == points[1][3], "the other side follows: {:?}", points[1]);
        ramp.turn(area(), 1, Part::Left, (190., 110.), true);
        let Ramp::Curve { points, .. } = &ramp else { unreachable!() };
        assert!(points[1][2].abs() < 1e-6 && (points[1][3] - 2.).abs() < 1e-6, "Shift moves one side: {:?}", points[1]);
    }

    #[test]
    fn shows_the_fields_of_the_selected_point() {
        let mut ramps = Ramps::default();
        assert!(ramps.shows("material›width") && ramps.shows("speed") && !ramps.shows("texture›gradient›point_1/color"));
        ramps.selected = Some(("texture›gradient".into(), 1));
        assert!(ramps.shows("texture›gradient›point_1/color") && !ramps.shows("texture›gradient›point_0/color"));
        assert!(!ramps.shows("other›gradient›point_1/color"));
    }

    #[test]
    fn reads_the_ramps_godot_lists() {
        let ramp: Ramp = serde_json::from_str(r#"{"kind":"gradient","points":[[0.0,0,0,0,1]],"mode":0,"space":0}"#).unwrap();
        assert_eq!(ramp, gradient(vec![[0., 0., 0., 0., 1.]]));
        let ramp: Ramp = serde_json::from_str(r#"{"kind":"curve","points":[[0,1,0,0,0,1]],"limits":[0,1,0,1]}"#).unwrap();
        assert_eq!(ramp, curve(vec![[0., 1., 0., 0., 0., 1.]]));
    }
}
