//! A window over the editor that cuts an image: a sheet into the frames of an
//! animation, or the region of a texture that a node or a resource shows. The
//! sheet is written once; a region, at the end of each drag, as in Godot.

use super::slices::{self, Area};
use super::{Change, Field, Picture, Sent};
use crate::dimmed::Cover;
use crate::document::{SpriteFrame, SpritePicture, SpriteTexture};
use crate::inspector::InputTarget;
use crate::messages::Flow;
use crate::{Workbench, theme};
use gpui::{
    Bounds, Context, Div, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, Window, canvas, div, fill, outline, point,
    prelude::*, px, rgb, rgba, size,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// The room around the image, to draw a region that leaves it.
const AROUND: f32 = 48.;
/// How near a handle or a line the pointer takes it, in points.
const NEAR: f32 = 8.;
const SETTINGS: f32 = 268.;

/// What is typed beside the image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Number {
    Count(usize),
    Size(usize),
    Gap(usize),
    Shift(usize),
    Region(usize),
    Margin(usize),
    Step(usize),
    StepGap(usize),
    StepShift(usize),
}

/// The columns and rows of a sheet, and the place of its frames, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    count: [i64; 2],
    size: [i64; 2],
    gap: [i64; 2],
    shift: [i64; 2],
    /// Whether the size was typed last: the count then follows it.
    sized: bool,
}

impl Grid {
    fn new(count: [i64; 2], image: [f64; 2]) -> Self {
        let mut grid = Self { count, size: [1, 1], gap: [0, 0], shift: [0, 0], sized: false };
        grid.fit(image);
        grid
    }

    /// Keeps the frames in the image: their size follows their count, or the contrary.
    fn fit(&mut self, image: [f64; 2]) {
        for (axis, image) in image.into_iter().enumerate() {
            let image = (image as i64).max(1);
            self.shift[axis] = self.shift[axis].clamp(0, image - 1);
            let room = image - self.shift[axis];
            self.gap[axis] = self.gap[axis].clamp(0, room);
            if self.sized {
                self.size[axis] = self.size[axis].clamp(1, room);
                self.count[axis] = (room + self.gap[axis]) / (self.size[axis] + self.gap[axis]);
            } else {
                self.count[axis] = self.count[axis].clamp(1, room);
                let between = self.count[axis] - 1;
                if between > 0 {
                    self.gap[axis] = self.gap[axis].min((room - self.count[axis]) / between);
                }
                self.size[axis] = ((room - self.gap[axis] * between) / self.count[axis]).max(1);
            }
        }
    }

    fn area(&self, frame: i64) -> Area {
        let at = [frame % self.count[0], frame / self.count[0]];
        let place = |axis: usize| (self.shift[axis] + at[axis] * (self.size[axis] + self.gap[axis])) as f64;
        [place(0), place(1), self.size[0] as f64, self.size[1] as f64]
    }

    /// The frame under a pixel, or the nearest one.
    fn at(&self, pixel: [f64; 2], nearest: bool) -> Option<i64> {
        let along = |axis: usize| {
            let at = ((pixel[axis] - self.shift[axis] as f64) / (self.size[axis] + self.gap[axis]) as f64).floor() as i64;
            let kept = at.clamp(0, self.count[axis] - 1);
            (nearest || kept == at).then_some(kept)
        };
        Some(along(1)? * self.count[0] + along(0)?)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum By {
    /// As they were chosen.
    #[default]
    Choice,
    Rows,
    Columns,
}

/// The order of the new frames. With the two directions, Godot's nine.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Order {
    by: By,
    /// From the right, from the bottom.
    turned: [bool; 2],
}

impl Order {
    fn sorted(self, chosen: &[i64], count: [i64; 2]) -> Vec<i64> {
        let mut frames = chosen.to_vec();
        if self.by != By::Choice {
            frames.sort_by_key(|frame| {
                let at = [frame % count[0], frame / count[0]];
                let place = |axis: usize| if self.turned[axis] { count[axis] - 1 - at[axis] } else { at[axis] };
                if self.by == By::Rows { (place(1), place(0)) } else { (place(0), place(1)) }
            });
        }
        frames
    }
}

struct Sheet {
    file: SpritePicture,
    clip: String,
    at: usize,
    grid: Grid,
    chosen: Vec<i64>,
    order: Order,
    last: Option<i64>,
    /// The pointer goes over frames: whether it chooses them or lets them go.
    sweep: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Snap {
    Free,
    #[default]
    Pixels,
    Grid,
    Slices,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    /// One of the eight handles, from the top left, clockwise.
    Handle(usize),
    Whole,
    /// A new region from this pixel.
    New,
    /// Left, top, right or bottom.
    Margin(usize),
}

struct Drag {
    grip: Grip,
    from: [f64; 2],
    /// What the region and the margins were.
    before: Area,
    margins: Vec<f64>,
}

struct Region {
    path: String,
    property: String,
    area: Area,
    /// The property of each margin that cuts the texture in nine, or none.
    names: Vec<String>,
    margins: Vec<f64>,
    snap: Snap,
    step: [f64; 2],
    gap: [f64; 2],
    shift: [f64; 2],
    slices: Option<Vec<Area>>,
    drag: Option<Drag>,
    /// The values to write, one at a time.
    writes: VecDeque<(String, Value)>,
    /// The request that asks Godot for the region as it is now.
    asked: Option<u64>,
    stale: bool,
}

enum Work {
    Sheet(Sheet),
    Region(Region),
}

pub(crate) struct Cutter {
    work: Work,
    /// None until Godot sent it.
    picture: Option<Arc<Picture>>,
    /// Points for a pixel of the image, or none to fit it.
    zoom: Option<f32>,
    /// Where the image can be drawn, and where it is.
    room: Bounds<Pixels>,
    image: Bounds<Pixels>,
}

/// What Godot tells of a region.
#[derive(Debug, Deserialize)]
pub(crate) struct Told {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    picture: String,
    #[serde(default)]
    region: Area,
    #[serde(default)]
    margins: Vec<(String, f64)>,
    #[serde(default)]
    pictures: HashMap<String, Sent>,
}

/// The nearest side of a cell: a grid with a gap has two for each cell.
fn snapped(value: f64, step: f64, gap: f64, shift: f64) -> f64 {
    if step <= 0. {
        return value;
    }
    let from = ((value - shift) / (step + gap)).floor() * (step + gap) + shift;
    let away = |place: &f64| (place - value).abs();
    [from, from + step, from + step + gap].into_iter().min_by(|a, b| away(a).total_cmp(&away(b))).unwrap_or(value)
}

/// The box around two corners.
fn between(a: [f64; 2], b: [f64; 2]) -> Area {
    [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()]
}

/// The region once a handle is at `to`. `uniform` keeps its shape, and
/// `centered` moves the other side too, as Godot does with ⇧ and ⌥.
fn resized(before: Area, handle: usize, to: [f64; 2], uniform: bool, centered: bool) -> Area {
    // Which side of each axis the handle holds: 0, 1, or none in the middle.
    let held = [[Some(0), None, Some(1), Some(1), Some(1), None, Some(0), Some(0)][handle], [Some(0), Some(0), Some(0), None, Some(1), Some(1), Some(1), None][handle]];
    let middle = [before[0] + before[2] / 2., before[1] + before[3] / 2.];
    let mut sides = [[before[0], before[0] + before[2]], [before[1], before[1] + before[3]]];
    let mut shares = [1.; 2];
    for axis in 0..2 {
        if let Some(side) = held[axis] {
            let still = if centered { middle[axis] } else { sides[axis][1 - side] };
            let was = sides[axis][side] - still;
            shares[axis] = if was == 0. { 1. } else { (to[axis] - still) / was };
            sides[axis][side] = to[axis];
            if centered {
                sides[axis][1 - side] = 2. * still - to[axis];
            }
        }
    }
    if uniform {
        let share = (0..2).filter(|axis| held[*axis].is_some()).map(|axis| shares[axis].abs()).fold(0., f64::max);
        for axis in 0..2 {
            let length = before[axis + 2] * share;
            sides[axis] = match held[axis].filter(|_| !centered) {
                Some(0) => [sides[axis][1] - length, sides[axis][1]],
                Some(_) => [sides[axis][0], sides[axis][0] + length],
                None => [middle[axis] - length / 2., middle[axis] + length / 2.],
            };
        }
    }
    between([sides[0][0], sides[1][0]], [sides[0][1], sides[1][1]])
}

/// The eight handles of a region, from the top left, clockwise.
fn handles([x, y, width, height]: Area) -> [[f64; 2]; 8] {
    let (middle, right, center, bottom) = (x + width / 2., x + width, y + height / 2., y + height);
    [[x, y], [middle, y], [right, y], [right, center], [right, bottom], [middle, bottom], [x, bottom], [x, center]]
}

/// The place of each margin's line: x for the left and right ones, y for the others.
fn lines(area: Area, margins: &[f64]) -> Vec<f64> {
    margins.iter().enumerate().map(|(side, margin)| if side < 2 { area[side] + margin } else { area[side - 2] + area[side] - margin }).collect()
}

fn inside(area: &Area, at: [f64; 2]) -> bool {
    (0..2).all(|axis| at[axis] >= area[axis] && at[axis] < area[axis] + area[axis + 2])
}

impl Region {
    fn snap(&self, at: [f64; 2]) -> [f64; 2] {
        match self.snap {
            Snap::Free | Snap::Slices => at,
            Snap::Pixels => at.map(f64::round),
            Snap::Grid => [0, 1].map(|axis| snapped(at[axis], self.step[axis], self.gap[axis], self.shift[axis])),
        }
    }

    /// What the pointer takes at a pixel, with this many pixels for `NEAR`.
    fn grip(&self, at: [f64; 2], near: f64) -> Grip {
        if self.snap != Snap::Slices
            && let Some(handle) = handles(self.area).iter().position(|place| (place[0] - at[0]).hypot(place[1] - at[1]) <= near)
        {
            return Grip::Handle(handle);
        }
        let line = lines(self.area, &self.margins).iter().enumerate().position(|(side, place)| (at[side % 2] - place).abs() <= near * 0.6);
        match line {
            Some(side) => Grip::Margin(side),
            None if inside(&self.area, at) => Grip::Whole,
            None => Grip::New,
        }
    }

    fn follow(&mut self, to: [f64; 2], modifiers: Modifiers) {
        let Some(Drag { grip, from, before, margins }) = &self.drag else { return };
        let (from, before) = (*from, *before);
        match *grip {
            Grip::Handle(handle) => self.area = resized(before, handle, self.snap(to), modifiers.shift, modifiers.alt),
            Grip::Whole => {
                let [x, y] = self.snap([before[0] + to[0] - from[0], before[1] + to[1] - from[1]]);
                self.area = [x, y, before[2], before[3]];
            }
            Grip::New => self.area = between(self.snap(from), self.snap(to)),
            Grip::Margin(side) => {
                let axis = side % 2;
                let value = if self.snap == Snap::Grid {
                    let at = self.snap(to)[axis];
                    if side < 2 { at - self.area[axis] } else { self.area[axis] + self.area[axis + 2] - at }
                } else {
                    margins[side] + if side < 2 { to[axis] - from[axis] } else { from[axis] - to[axis] }
                };
                self.margins[side] = if self.snap == Snap::Pixels { value.round() } else { value }.max(0.);
            }
        }
    }

    /// Writes what the drag changed.
    fn release(&mut self) {
        let Some(Drag { grip, before, margins, .. }) = self.drag.take() else { return };
        if let Grip::Margin(side) = grip {
            if self.margins[side] != margins[side] {
                self.writes.push_back((self.margin_name(side), json!(self.margins[side])));
            }
        } else if grip == Grip::New && (self.area[2] <= 0. || self.area[3] <= 0.) {
            // A click outside draws nothing.
            self.area = before;
        } else if self.area != before {
            self.write_area();
        }
    }

    fn write_area(&mut self) {
        self.writes.push_back((self.property.clone(), json!(self.area)));
    }

    /// The margins are in the node or the resource that has the region.
    fn margin_name(&self, side: usize) -> String {
        match self.property.rsplit_once('›') {
            Some((owner, _)) => format!("{owner}›{}", self.names[side]),
            None => self.names[side].clone(),
        }
    }

    fn cancel(&mut self) -> bool {
        self.drag.take().map(|drag| (self.area, self.margins) = (drag.before, drag.margins)).is_some()
    }
}

impl Cutter {
    pub(super) fn sheet(file: SpritePicture, picture: Arc<Picture>, clip: String, at: usize) -> Self {
        let grid = Grid::new(slices::guess(&picture.pixels), picture.size);
        let sheet = Sheet { file, clip, at, grid, chosen: Vec::new(), order: Order::default(), last: None, sweep: None };
        Self { work: Work::Sheet(sheet), picture: Some(picture), zoom: None, room: Bounds::default(), image: Bounds::default() }
    }

    /// The points of a pixel of the image.
    fn scale(&self) -> f32 {
        self.zoom.unwrap_or_else(|| {
            let [width, height] = self.picture.as_ref().map_or([1., 1.], |picture| picture.size.map(|side| (side as f32).max(1.)));
            let fit = |room: Pixels, side: f32| (f32::from(room) - 2. * AROUND) / side;
            fit(self.room.size.width, width).min(fit(self.room.size.height, height)).clamp(0.05, 32.)
        })
    }

    fn pixel(&self, at: Point<Pixels>) -> [f64; 2] {
        let scale = self.scale();
        [f32::from(at.x - self.image.left()) / scale, f32::from(at.y - self.image.top()) / scale].map(f64::from)
    }

    /// Whether undo, redo and save go on behind the window.
    pub(crate) fn live(&self) -> bool {
        matches!(self.work, Work::Region(_))
    }

    fn press(&mut self, at: Point<Pixels>, modifiers: Modifiers) {
        let pixel = self.pixel(at);
        let near = f64::from(NEAR / self.scale());
        match &mut self.work {
            Work::Sheet(sheet) => {
                let Some(frame) = sheet.grid.at(pixel, false) else { return };
                let choose = !sheet.chosen.contains(&frame);
                match sheet.last.filter(|_| modifiers.shift) {
                    Some(last) => {
                        let range: Vec<i64> = if last <= frame { (last..=frame).collect() } else { (frame..=last).rev().collect() };
                        sheet.chosen.retain(|chosen| !range.contains(chosen));
                        sheet.chosen.extend(range);
                    }
                    None if choose => sheet.chosen.push(frame),
                    None => sheet.chosen.retain(|chosen| *chosen != frame),
                }
                sheet.last = Some(frame);
                sheet.sweep = (!modifiers.shift).then_some(choose);
            }
            Work::Region(region) => {
                let grip = region.grip(pixel, near);
                if region.snap == Snap::Slices && !matches!(grip, Grip::Margin(_)) {
                    let found = region.slices.iter().flatten().find(|slice| inside(slice, pixel)).copied();
                    if let Some(slice) = found {
                        // ⌘ takes this drawing with the others.
                        let next = if crate::keys::command(modifiers) {
                            let [x, y, width, height] = region.area;
                            let far = |area: Area, axis: usize| area[axis] + area[axis + 2];
                            between([x.min(slice[0]), y.min(slice[1])], [(x + width).max(far(slice, 0)), (y + height).max(far(slice, 1))])
                        } else {
                            slice
                        };
                        if std::mem::replace(&mut region.area, next) != next {
                            region.write_area();
                        }
                    }
                    return;
                }
                region.drag = Some(Drag { grip, from: pixel, before: region.area, margins: region.margins.clone() });
            }
        }
    }

    /// Whether the pointer changed something.
    fn drag(&mut self, at: Point<Pixels>, modifiers: Modifiers) -> bool {
        let pixel = self.pixel(at);
        match &mut self.work {
            Work::Sheet(sheet) => {
                let (Some(choose), Some(frame)) = (sheet.sweep, sheet.grid.at(pixel, false)) else { return false };
                if sheet.chosen.contains(&frame) == choose {
                    return false;
                }
                if choose { sheet.chosen.push(frame) } else { sheet.chosen.retain(|chosen| *chosen != frame) }
                sheet.last = Some(frame);
                true
            }
            Work::Region(region) => {
                region.follow(pixel, modifiers);
                region.drag.is_some()
            }
        }
    }

    fn release(&mut self) {
        match &mut self.work {
            Work::Sheet(sheet) => sheet.sweep = None,
            Work::Region(region) => region.release(),
        }
    }
}

impl Workbench {
    /// Opens the window on a region of the selected node, or of one of its resources.
    pub(crate) fn open_region(&mut self, property: &str) {
        let Some(path) = self.properties.path.clone() else { return };
        self.number_input = None;
        self.status.clear();
        let region = Region {
            path,
            property: property.to_owned(),
            area: [0.; 4],
            names: Vec::new(),
            margins: Vec::new(),
            snap: Snap::default(),
            step: [16.; 2],
            gap: [0.; 2],
            shift: [0.; 2],
            slices: None,
            drag: None,
            writes: VecDeque::new(),
            asked: None,
            stale: true,
        };
        self.sprites.cutter = Some(Cutter { work: Work::Region(region), picture: None, zoom: None, room: Bounds::default(), image: Bounds::default() });
    }

    /// The scene came back: the region may be another one, such as after ⌘Z.
    pub(crate) fn refresh_cutter(&mut self) {
        if let Some(Cutter { work: Work::Region(region), .. }) = &mut self.sprites.cutter {
            region.stale = true;
        }
    }

    pub(super) fn follow_cutter(&mut self) {
        if self.busy() || self.properties.pending_edit.is_some() {
            return;
        }
        let Some(Cutter { work: Work::Region(region), .. }) = &mut self.sprites.cutter else { return };
        if let Some((name, value)) = region.writes.pop_front() {
            region.stale = true;
            if let Err(error) = self.edit_property(&name, value) {
                self.status = error;
            }
        } else if region.stale && region.asked.is_none() && region.drag.is_none() {
            region.stale = false;
            let request = self.properties.next_request();
            region.asked = Some(request);
            let message = json!({ "request": request, "path": region.path, "property": region.property, "pictures": self.sprites.pictures.keys().collect::<Vec<_>>() });
            self.send(&format!("region {message}"));
        }
    }

    pub(crate) fn on_region(&mut self, message: Told, cx: &mut Context<Self>) -> Flow {
        self.sprites.keep(message.pictures);
        let Some(cutter) = &mut self.sprites.cutter else { return Flow::Break(None) };
        let Work::Region(region) = &mut cutter.work else { return Flow::Break(None) };
        if region.asked.take_if(|asked| *asked == message.request).is_none() {
            return Flow::Break(None);
        }
        let picture = self.sprites.pictures.get(&message.picture);
        if let Some(error) = message.error.or_else(|| picture.is_none().then(|| "Cette texture n’a pas d’image à découper.".into())) {
            self.sprites.cutter = None;
            self.status = error;
        } else if region.drag.is_none() && region.writes.is_empty() {
            region.area = message.region;
            (region.names, region.margins) = message.margins.into_iter().unzip();
            if cutter.picture.as_ref().zip(picture).is_none_or(|(old, new)| !Arc::ptr_eq(old, new)) {
                region.slices = None;
            }
            cutter.picture = picture.cloned();
            if region.snap == Snap::Slices {
                self.find_slices();
            }
        }
        cx.notify();
        Flow::Continue(())
    }

    fn find_slices(&mut self) {
        if let Some(Cutter { work: Work::Region(region), picture: Some(picture), .. }) = &mut self.sprites.cutter {
            region.slices.get_or_insert_with(|| {
                // Godot may have sent a smaller copy.
                let share = [picture.size[0] / f64::from(picture.pixels.width()), picture.size[1] / f64::from(picture.pixels.height())];
                slices::islands(&picture.pixels).into_iter().map(|[x, y, width, height]| [x * share[0], y * share[1], width * share[0], height * share[1]]).collect()
            });
        }
    }

    pub(super) fn finish_cut(&mut self, which: Number, value: f64) -> Result<(), String> {
        let Some(cutter) = &mut self.sprites.cutter else { return Ok(()) };
        let image = cutter.picture.as_ref().map_or([1., 1.], |picture| picture.size);
        match &mut cutter.work {
            Work::Sheet(sheet) => {
                let (grid, whole) = (&mut sheet.grid, value.round() as i64);
                match which {
                    Number::Count(axis) => (grid.count[axis], grid.sized) = (whole, false),
                    Number::Size(axis) => (grid.size[axis], grid.sized) = (whole, true),
                    Number::Gap(axis) => grid.gap[axis] = whole,
                    Number::Shift(axis) => grid.shift[axis] = whole,
                    _ => return Ok(()),
                }
                grid.fit(image);
                sheet.chosen.clear();
                sheet.last = None;
            }
            Work::Region(region) => match which {
                Number::Region(part) => {
                    if part > 1 && value < 0. {
                        return Err("La taille d’une région ne peut pas être négative.".into());
                    }
                    region.area[part] = value;
                    region.write_area();
                }
                Number::Margin(side) => {
                    region.margins[side] = value.max(0.);
                    let name = region.margin_name(side);
                    region.writes.push_back((name, json!(region.margins[side])));
                }
                Number::Step(axis) => region.step[axis] = value.max(0.),
                Number::StepGap(axis) => region.gap[axis] = value.max(0.),
                Number::StepShift(axis) => region.shift[axis] = value,
                _ => {}
            },
        }
        Ok(())
    }

    /// The chosen frames of the sheet go in the animation.
    fn add_sheet(&mut self) {
        let Some(Cutter { work: Work::Sheet(sheet), .. }) = &self.sprites.cutter else { return };
        let frames: Vec<SpriteFrame> = sheet
            .order
            .sorted(&sheet.chosen, sheet.grid.count)
            .into_iter()
            .map(|frame| SpriteFrame { texture: SpriteTexture::Part(sheet.file.clone(), sheet.grid.area(frame)), duration: 1. })
            .collect();
        if frames.is_empty() {
            self.status = "Choisissez d’abord des images de la planche.".into();
            return;
        }
        let change = Change::Insert { clip: sheet.clip.clone(), at: sheet.at, frames };
        self.close_cutter();
        self.change_sprite(change);
    }

    fn close_cutter(&mut self) {
        self.sprites.cutter = None;
        self.number_input = None;
    }

    /// The keys of the window. No other key passes while it is open.
    pub(crate) fn cutter_key(&mut self, key: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(cutter) = &mut self.sprites.cutter else { return false };
        if self.number_input.is_some() {
            return self.number_key(key, cx);
        }
        match key.key.as_str() {
            "escape" => {
                let cancelled = if let Work::Region(region) = &mut cutter.work { region.cancel() } else { false };
                if !cancelled {
                    self.close_cutter();
                }
            }
            "enter" if !cutter.live() => self.add_sheet(),
            "enter" => self.close_cutter(),
            "a" if crate::keys::command(key.modifiers) => self.choose_sheet(true),
            "=" | "+" => self.zoom_cutter(1.5),
            "-" => self.zoom_cutter(1. / 1.5),
            "0" => cutter.zoom = None,
            _ => {}
        }
        true
    }

    fn choose_sheet(&mut self, all: bool) {
        if let Some(Cutter { work: Work::Sheet(sheet), .. }) = &mut self.sprites.cutter {
            sheet.chosen = if all { (0..sheet.grid.count[0] * sheet.grid.count[1]).collect() } else { Vec::new() };
        }
    }

    fn zoom_cutter(&mut self, by: f32) {
        if let Some(cutter) = &mut self.sprites.cutter {
            cutter.zoom = Some((cutter.scale() * by).clamp(0.05, 64.));
        }
    }

    pub(super) fn cutter_waits(&self) -> bool {
        matches!(&self.sprites.cutter, Some(Cutter { work: Work::Region(region), .. }) if region.stale || region.asked.is_some() || !region.writes.is_empty())
    }

    pub(crate) fn cutter_window(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let cutter = self.sprites.cutter.as_ref()?;
        let palette = theme::get();
        let room = window.viewport_size();
        let (title, name) = match &cutter.work {
            Work::Sheet(sheet) => ("Découper une planche", sheet.file.path.trim_start_matches("res://").to_owned()),
            Work::Region(region) => ("Région de la texture", region.path.clone()),
        };
        let zoom = theme::tool_group()
            .child(self.tile_button("−", "cut:zoom:out".into(), false, cx, |this| this.zoom_cutter(1. / 1.5)))
            .child(self.tile_button("Ajuster", "cut:zoom:fit".into(), cutter.zoom.is_none(), cx, |this| {
                if let Some(cutter) = &mut this.sprites.cutter {
                    cutter.zoom = None;
                }
            }))
            .child(self.tile_button("+", "cut:zoom:in".into(), false, cx, |this| this.zoom_cutter(1.5)));
        let settings = match &cutter.work {
            Work::Sheet(sheet) => self.sheet_settings(sheet, cx),
            Work::Region(region) => self.region_settings(region, cx),
        };
        let status = (!self.status.is_empty()).then(|| div().flex_1().min_w_0().truncate().text_color(rgb(palette.muted)).child(self.status.clone()));
        let buttons = match &cutter.work {
            Work::Sheet(sheet) => {
                let label = match sheet.chosen.len() {
                    0 => "Aucune image choisie".into(),
                    1 => "Ajouter 1 image".into(),
                    count => format!("Ajouter {count} images"),
                };
                div()
                    .child(self.tile_button("Annuler", "cut:cancel".into(), false, cx, Self::close_cutter))
                    .child(self.tile_button(label, "cut:add".into(), !sheet.chosen.is_empty(), cx, Self::add_sheet))
            }
            Work::Region(_) => div().child(self.tile_button("Fermer", "cut:close".into(), true, cx, Self::close_cutter)),
        };
        let window_box = div()
            .relative()
            .w(room.width * 0.82)
            .h(room.height * 0.86)
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(theme::medium())
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.panel))
            .text_size(theme::text(12.))
            .child(self.cover(Cover::Dialog, cx))
            .children(self.point_of("floating:cutter".into(), cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                    .child(div().flex_1().min_w_0().truncate().text_color(rgb(palette.muted)).child(name))
                    .child(zoom),
            )
            .child(
                div().flex_1().min_h_0().flex().border_t_1().border_b_1().border_color(rgb(palette.border)).child(self.cutter_image(cutter, cx)).child(
                    div()
                        .id("cut-settings")
                        .w(px(theme::wide(SETTINGS)))
                        .h_full()
                        .flex_none()
                        .overflow_y_scroll()
                        .border_l_1()
                        .border_color(rgb(palette.border))
                        .p_3()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(settings),
                ),
            )
            .child(div().flex().flex_none().items_center().justify_end().gap_3().px_3().py_2().children(status).child(buttons.flex().flex_none().gap_2()));
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x0000_0080))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(window_box),
        )
    }

    fn cutter_image(&self, cutter: &Cutter, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::get();
        let scale = cutter.scale();
        let entity = cx.entity();
        let measured = entity.clone();
        let pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(palette.window))
            .child(canvas(move |bounds, _, cx| measured.update(cx, |this, cx| {
                // The image fits once its room is known.
                if let Some(cutter) = &mut this.sprites.cutter && std::mem::replace(&mut cutter.room, bounds) != bounds {
                    cx.notify();
                }
            }), |_, _, _, _| {}).absolute().inset_0());
        let Some(picture) = &cutter.picture else { return pane };
        let [width, height] = picture.size.map(|side| px(side as f32 * scale));
        let place = move |bounds: Bounds<Pixels>, [x, y, width, height]: Area| {
            let at = |value: f64| px(value as f32 * scale);
            Bounds::new(bounds.origin + point(at(x), at(y)), size(at(width), at(height)))
        };
        let mut dark: Vec<Area> = Vec::new();
        let mut thin: Vec<Area> = Vec::new();
        let mut thick: Vec<Area> = Vec::new();
        let mut knobs: Vec<[f64; 2]> = Vec::new();
        let mut cuts: Vec<(usize, f64)> = Vec::new();
        let mut numbers = Vec::new();
        let mut grid = None;
        let [image_width, image_height] = picture.size;
        match &cutter.work {
            Work::Sheet(sheet) => {
                let count = sheet.grid.count[0] * sheet.grid.count[1];
                // Lines closer than this would hide the image.
                if sheet.grid.size.iter().all(|side| *side as f32 * scale >= 3.) {
                    thin.extend((0..count.min(16384)).map(|frame| sheet.grid.area(frame)));
                }
                for (number, frame) in sheet.order.sorted(&sheet.chosen, sheet.grid.count).into_iter().enumerate() {
                    let area = sheet.grid.area(frame);
                    thick.push(area);
                    if number < 1024 && area[2] as f32 * scale >= 14. {
                        let [x, y, ..] = area.map(|value| px(value as f32 * scale));
                        numbers.push(
                            div().absolute().left(x + px(2.)).top(y + px(2.)).px(px(3.)).rounded(px(3.)).bg(rgb(palette.accent)).text_color(rgb(palette.window)).text_size(px(10.)).child((number + 1).to_string()),
                        );
                    }
                }
            }
            Work::Region(region) => {
                let [x, y, width, height] = region.area;
                // The image shows whole, darker around the region.
                let (left, top) = (x.clamp(0., image_width), y.clamp(0., image_height));
                let (right, bottom) = ((x + width).clamp(0., image_width), (y + height).clamp(0., image_height));
                dark.extend([
                    [0., 0., image_width, top],
                    [0., bottom, image_width, image_height - bottom],
                    [0., top, left, bottom - top],
                    [right, top, image_width - right, bottom - top],
                ]);
                thick.push(region.area);
                if region.snap == Snap::Slices {
                    thin.extend(region.slices.iter().flatten().take(4096));
                } else {
                    knobs.extend(handles(region.area));
                }
                if region.snap == Snap::Grid {
                    grid = Some((region.step, region.gap, region.shift));
                }
                cuts.extend(lines(region.area, &region.margins).into_iter().enumerate().map(|(side, at)| (side % 2, at)));
            }
        }
        let accent = palette.accent;
        let drawing = canvas(
            move |bounds: Bounds<Pixels>, _, cx: &mut gpui::App| {
                entity.update(cx, |this, _| {
                    if let Some(cutter) = &mut this.sprites.cutter {
                        cutter.image = bounds;
                    }
                });
            },
            move |bounds, (), window, _| {
                for area in &dark {
                    window.paint_quad(fill(place(bounds, *area), rgba(0x0000_0088)));
                }
                if let Some((step, gap, shift)) = grid {
                    for (axis, length) in [image_width, image_height].into_iter().enumerate() {
                        let every = step[axis] + gap[axis];
                        if step[axis] <= 0. || every as f32 * scale < 4. {
                            continue;
                        }
                        let mut at = shift[axis].rem_euclid(every);
                        while at <= length {
                            for side in [at, at + step[axis]] {
                                let line = if axis == 0 { [side, 0., 0., image_height] } else { [0., side, image_width, 0.] };
                                let mut line = place(bounds, line);
                                line.size.width = line.size.width.max(px(1.));
                                line.size.height = line.size.height.max(px(1.));
                                window.paint_quad(fill(line, rgba(0xffff_ff30)));
                            }
                            at += every;
                        }
                    }
                }
                for area in &thin {
                    window.paint_quad(outline(place(bounds, *area), rgba(0xffff_ff50), gpui::BorderStyle::Solid));
                }
                for area in &thick {
                    window.paint_quad(outline(place(bounds, *area), rgb(accent), gpui::BorderStyle::Solid).border_widths(px(2.)));
                }
                for (axis, at) in &cuts {
                    let at = px(*at as f32 * scale);
                    let far = px(AROUND * 0.7);
                    let (from, to) = if *axis == 0 {
                        (point(bounds.left() + at, bounds.top() - far), point(bounds.left() + at, bounds.bottom() + far))
                    } else {
                        (point(bounds.left() - far, bounds.top() + at), point(bounds.right() + far, bounds.top() + at))
                    };
                    let mut line = PathBuilder::stroke(px(1.5)).dash_array(&[px(6.), px(4.)]);
                    line.move_to(from);
                    line.line_to(to);
                    if let Ok(line) = line.build() {
                        window.paint_path(line, rgb(0x00ff_b040));
                    }
                }
                for [x, y] in &knobs {
                    let center = bounds.origin + point(px(*x as f32 * scale), px(*y as f32 * scale));
                    let knob = Bounds::new(center - point(px(4.5), px(4.5)), size(px(9.), px(9.)));
                    window.paint_quad(fill(knob, rgb(0x00ff_ffff)).corner_radii(px(4.5)).border_widths(px(1.5)).border_color(rgb(accent)));
                }
            },
        )
        .absolute()
        .inset_0();
        let image = div()
            .relative()
            .flex_none()
            .m(px(AROUND))
            .w(width)
            .h(height)
            .child(gpui::img(picture.shown.clone()).w(width).h(height))
            .child(drawing)
            .children(numbers);
        pane.child(
            div()
                .id("cut-image")
                .relative()
                .children(self.point_of("cut:image".into(), cx))
                .size_full()
                .overflow_scroll()
                .cursor_crosshair()
                .child(div().flex().items_center().justify_center().min_w_full().min_h_full().w(width + px(2. * AROUND)).h(height + px(2. * AROUND)).child(image))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        window.focus(&this.focus, cx);
                        this.number_input = None;
                        if let Some(cutter) = &mut this.sprites.cutter {
                            cutter.press(event.position, event.modifiers);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                    if event.pressed_button == Some(MouseButton::Left)
                        && let Some(cutter) = &mut this.sprites.cutter
                        && cutter.drag(event.position, event.modifiers)
                    {
                        cx.notify();
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::release_cutter))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_cutter)),
        )
    }

    fn release_cutter(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(cutter) = &mut self.sprites.cutter {
            cutter.release();
            cx.notify();
        }
    }

    fn cut_field(&self, label: &'static str, value: String, which: Number, cx: &mut Context<Self>) -> Div {
        self.property_field(InputTarget::Sprite(Field::Cut(which)), label, value, true, format!("cut:{which:?}"), cx)
    }

    fn cut_pair(&self, label: &'static str, names: [&'static str; 2], values: [String; 2], which: fn(usize) -> Number, cx: &mut Context<Self>) -> Div {
        let [first, second] = values;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(div().w(px(theme::wide(88.))).flex_none().truncate().text_color(rgb(theme::get().muted)).child(label))
            .child(self.cut_field(names[0], first, which(0), cx))
            .child(self.cut_field(names[1], second, which(1), cx))
    }

    fn sheet_settings(&self, sheet: &Sheet, cx: &mut Context<Self>) -> Vec<Div> {
        let grid = &sheet.grid;
        let whole = |values: [i64; 2]| values.map(|value| value.to_string());
        let muted = rgb(theme::get().muted);
        let title = |text: &'static str| div().flex_none().pt_1().font_weight(gpui::FontWeight::SEMIBOLD).child(text);
        let order = |label: &'static str, by: By, cx: &mut Context<Self>| {
            self.tile_button(label, format!("cut:order:{by:?}"), sheet.order.by == by, cx, move |this| this.with_sheet(|sheet| sheet.order.by = by))
        };
        let turned = |axis: usize, labels: [&'static str; 2], cx: &mut Context<Self>| {
            let on = sheet.order.turned[axis];
            self.tile_button(labels[usize::from(on)], format!("cut:turn:{axis}"), on, cx, move |this| this.with_sheet(|sheet| sheet.order.turned[axis] = !on))
        };
        let wrap = || div().flex().flex_none().flex_wrap().gap_1();
        let mut rows = vec![
            title("Images"),
            self.cut_pair("Nombre", ["↔", "↕"], whole(grid.count), Number::Count, cx),
            self.cut_pair("Taille", ["L", "H"], whole(grid.size), Number::Size, cx),
            self.cut_pair("Espacement", ["x", "y"], whole(grid.gap), Number::Gap, cx),
            self.cut_pair("Décalage", ["x", "y"], whole(grid.shift), Number::Shift, cx),
            wrap().child(self.tile_button("Deviner", "cut:guess".into(), false, cx, |this| {
                if let Some(Cutter { work: Work::Sheet(sheet), picture: Some(picture), .. }) = &mut this.sprites.cutter {
                    sheet.grid = Grid::new(slices::guess(&picture.pixels), picture.size);
                    sheet.chosen.clear();
                }
            })),
            title("Choix"),
            wrap()
                .child(self.tile_button("Tout", "cut:all".into(), false, cx, |this| this.choose_sheet(true)))
                .child(self.tile_button("Rien", "cut:none".into(), false, cx, |this| this.choose_sheet(false))),
            div().flex_none().text_color(muted).child(crate::keys::label("Cliquez sur une image, ou glissez sur plusieurs. ⇧ prend toutes celles jusqu’à la dernière.")),
            title("Ordre"),
            wrap().child(order("Comme choisi", By::Choice, cx)).child(order("Par ligne", By::Rows, cx)).child(order("Par colonne", By::Columns, cx)),
        ];
        if sheet.order.by != By::Choice {
            rows.push(wrap().child(turned(0, ["De gauche à droite", "De droite à gauche"], cx)).child(turned(1, ["De haut en bas", "De bas en haut"], cx)));
        }
        rows
    }

    fn with_sheet(&mut self, change: impl FnOnce(&mut Sheet)) {
        if let Some(Cutter { work: Work::Sheet(sheet), .. }) = &mut self.sprites.cutter {
            change(sheet);
        }
    }

    fn region_settings(&self, region: &Region, cx: &mut Context<Self>) -> Vec<Div> {
        let short = crate::properties::short;
        let title = |text: &'static str| div().flex_none().pt_1().font_weight(gpui::FontWeight::SEMIBOLD).child(text);
        let snap = |label: &'static str, snap: Snap, cx: &mut Context<Self>| {
            self.tile_button(label, format!("cut:snap:{snap:?}"), region.snap == snap, cx, move |this| {
                if let Some(Cutter { work: Work::Region(region), .. }) = &mut this.sprites.cutter {
                    region.snap = snap;
                }
                if snap == Snap::Slices {
                    this.find_slices();
                }
            })
        };
        let [x, y, width, height] = region.area.map(short);
        let mut rows = vec![
            title("Région"),
            self.cut_pair("Position", ["x", "y"], [x, y], Number::Region, cx),
            self.cut_pair("Taille", ["L", "H"], [width, height], |axis| Number::Region(axis + 2), cx),
        ];
        if let [left, top, right, bottom] = region.margins[..] {
            rows.push(title("Marges"));
            rows.push(self.cut_pair("Gauche, droite", ["", ""], [left, right].map(short), |side| Number::Margin(side * 2), cx));
            rows.push(self.cut_pair("Haut, bas", ["", ""], [top, bottom].map(short), |side| Number::Margin(side * 2 + 1), cx));
        }
        rows.push(title("Aimanter"));
        rows.push(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .gap_1()
                .child(snap("Non", Snap::Free, cx))
                .child(snap("Pixels", Snap::Pixels, cx))
                .child(snap("Grille", Snap::Grid, cx))
                .child(snap("Dessins", Snap::Slices, cx)),
        );
        if region.snap == Snap::Grid {
            rows.push(self.cut_pair("Pas", ["x", "y"], region.step.map(short), Number::Step, cx));
            rows.push(self.cut_pair("Espacement", ["x", "y"], region.gap.map(short), Number::StepGap, cx));
            rows.push(self.cut_pair("Décalage", ["x", "y"], region.shift.map(short), Number::StepShift, cx));
        }
        let hint = match region.snap {
            Snap::Slices => "Cliquez sur un dessin pour prendre son contour. ⌘ l’ajoute à la région.",
            _ => "Glissez un coin, un côté ou la région. ⇧ garde les proportions, ⌥ garde le centre. Glissez ailleurs pour en tracer une autre.",
        };
        rows.push(div().flex_none().text_color(rgb(theme::get().muted)).child(crate::keys::label(hint)));
        rows
    }

    /// Where a pixel of the image is in the window, for the tests.
    pub(crate) fn cut_place(&self, [x, y]: [f64; 2]) -> Point<Pixels> {
        let cutter = self.sprites.cutter.as_ref().expect("the window is open");
        let scale = cutter.scale();
        cutter.image.origin + point(px(x as f32 * scale), px(y as f32 * scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_keeps_its_frames_in_the_image() {
        let mut grid = Grid::new([4, 2], [64., 48.]);
        assert_eq!((grid.size, grid.area(5)), ([16, 24], [16., 24., 16., 24.]));
        assert_eq!((grid.at([17., 30.], false), grid.at([99., 0.], false), grid.at([99., 0.], true)), (Some(5), None, Some(3)));
        (grid.size, grid.gap, grid.shift, grid.sized) = ([10, 10], [2, 0], [4, 8], true);
        grid.fit([64., 48.]);
        assert_eq!((grid.count, grid.area(6)), ([5, 4], [16., 18., 10., 10.]));
        (grid.count, grid.sized) = ([0, 500], false);
        grid.fit([64., 48.]);
        assert_eq!((grid.count, grid.size[1]), ([1, 40], 1), "a frame has a pixel at least");
    }

    #[test]
    fn orders_the_frames_of_a_sheet() {
        let sorted = |by, turned| Order { by, turned }.sorted(&[4, 0, 5, 1], [3, 2]);
        assert_eq!(sorted(By::Choice, [true, true]), [4, 0, 5, 1]);
        assert_eq!(sorted(By::Rows, [false, false]), [0, 1, 4, 5]);
        assert_eq!(sorted(By::Rows, [true, false]), [1, 0, 5, 4]);
        assert_eq!(sorted(By::Rows, [false, true]), [4, 5, 0, 1]);
        assert_eq!(sorted(By::Columns, [false, false]), [0, 1, 4, 5]);
        assert_eq!(sorted(By::Columns, [true, true]), [5, 4, 1, 0]);
    }

    #[test]
    fn a_handle_resizes_a_region() {
        let before = [10., 10., 20., 10.];
        assert_eq!(resized(before, 4, [40., 30.], false, false), [10., 10., 30., 20.]);
        assert_eq!(resized(before, 0, [0., 5.], false, false), [0., 5., 30., 15.]);
        assert_eq!(resized(before, 3, [40., 99.], false, false), [10., 10., 30., 10.], "a side moves along one axis");
        assert_eq!(resized(before, 3, [5., 0.], false, false), [5., 10., 5., 10.], "past the other side");
        assert_eq!(resized(before, 4, [50., 12.], true, false), [10., 10., 40., 20.]);
        assert_eq!(resized(before, 3, [35., 0.], false, true), [5., 10., 30., 10.]);
        assert_eq!(resized(before, 5, [0., 30.], true, false), [0., 10., 40., 20.]);
    }

    #[test]
    fn snaps_to_both_sides_of_a_gap() {
        assert_eq!([3., 9., 15., 17.5, 19.].map(|value| snapped(value, 16., 2., 0.)), [0., 16., 16., 18., 18.]);
        assert_eq!((snapped(9., 16., 0., 4.), snapped(-5., 16., 0., 0.), snapped(7.3, 0., 0., 0.)), (4., 0., 7.3));
    }
}
