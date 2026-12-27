//! The curve view of the Animation panel. Each Bézier segment is a cubic in
//! (time, value) space, as Godot evaluates it: from a key, through the key plus
//! its out handle and the next key plus its in handle, to the next key. A drag
//! is drawn here while it lasts, then Godot applies it as one key edit.

use super::{Clip, NAME_COLUMN, ROW, Track, seconds, tick_step};
use crate::{Workbench, theme};
use gpui::{
    Bounds, ContentMask, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point,
    TextAlign, Window, canvas, div, fill, point, prelude::*, px, quad, rgb, size,
};

/// How close to a key or handle a click must land, in pixels.
pub const HIT_RADIUS: f32 = 7.;
/// A press that moves less than this is a click.
const DRAG_THRESHOLD: f32 = 3.;
/// Points drawn per Bézier segment.
const SEGMENT_SAMPLES: usize = 24;
/// Godot's linear handle mode: the key has no handles to drag.
const LINEAR: i64 = 1;
const BALANCED: i64 = 2;
const MIRRORED: i64 = 3;

/// A key of a Bézier track. Handles are offsets in time and value from the key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BezierKey {
    pub time: f64,
    pub value: f64,
    pub in_handle: [f64; 2],
    pub out_handle: [f64; 2],
}

impl BezierKey {
    /// A key from its time and the value, in handle and out handle Godot reports.
    pub fn new(time: f64, [value, in_t, in_v, out_t, out_v]: [f64; 5]) -> Self {
        BezierKey { time, value, in_handle: [in_t, in_v], out_handle: [out_t, out_v] }
    }

    /// Where a part of the key is drawn, in (time, value).
    pub fn point(&self, part: Part) -> (f64, f64) {
        match part {
            Part::Key => (self.time, self.value),
            Part::In => (self.time + self.in_handle[0], self.value + self.in_handle[1]),
            Part::Out => (self.time + self.out_handle[0], self.value + self.out_handle[1]),
        }
    }
}

/// What a click or a drag holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Key,
    In,
    Out,
}

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Key => "key",
            Part::In => "in",
            Part::Out => "out",
        }
    }
}

/// A Bézier track of the open clip, with its keys and handle modes.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveTrack {
    pub index: usize,
    pub keys: Vec<BezierKey>,
    pub modes: Vec<i64>,
}

impl CurveTrack {
    pub fn from_track(index: usize, track: &Track) -> Option<Self> {
        if track.kind != "bezier" {
            return None;
        }
        let keys = track
            .keys
            .iter()
            .zip(&track.curve)
            .map(|(time, fields)| BezierKey::new(*time, *fields))
            .collect();
        Some(CurveTrack { index, keys, modes: track.modes.clone() })
    }

    pub fn mode(&self, key: usize) -> i64 {
        self.modes.get(key).copied().unwrap_or(0)
    }
}

/// The Bézier tracks of a clip.
pub fn curve_tracks(clip: &Clip) -> Vec<CurveTrack> {
    clip.tracks.iter().enumerate().filter_map(|(index, track)| CurveTrack::from_track(index, track)).collect()
}

/// Maps clip time to x and curve values to y inside a rectangle of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveView {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub length: f64,
    /// The values at the bottom and the top edge.
    pub min: f64,
    pub max: f64,
}

impl CurveView {
    /// Fits the values of the keys and the tips of their handles, with a margin.
    pub fn fit<'a>(
        (left, top, width, height): (f32, f32, f32, f32),
        length: f64,
        keys: impl IntoIterator<Item = &'a BezierKey>,
    ) -> Self {
        let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
        for key in keys {
            for part in [Part::Key, Part::In, Part::Out] {
                let value = key.point(part).1;
                if value.is_finite() {
                    min = min.min(value);
                    max = max.max(value);
                }
            }
        }
        if min > max {
            (min, max) = (-1., 1.);
        } else if max - min < 1e-4 {
            // A flat curve gets one unit of room around it.
            (min, max) = (min - 0.5, max + 0.5);
        } else {
            let margin = (max - min) * 0.15;
            (min, max) = (min - margin, max + margin);
        }
        CurveView { left, top, width: width.max(1.), height: height.max(1.), length: length.max(1e-6), min, max }
    }

    pub fn x(&self, time: f64) -> f32 {
        self.left + self.width * (time / self.length) as f32
    }

    pub fn y(&self, value: f64) -> f32 {
        self.top + self.height * ((self.max - value) / (self.max - self.min)) as f32
    }

    pub fn time_at(&self, x: f32) -> f64 {
        ((x - self.left) / self.width) as f64 * self.length
    }

    pub fn value_at(&self, y: f32) -> f64 {
        self.max - ((y - self.top) / self.height) as f64 * (self.max - self.min)
    }

    pub fn pixel(&self, (time, value): (f64, f64)) -> (f32, f32) {
        (self.x(time), self.y(value))
    }

    /// Seconds per pixel along x, and value per pixel along y, downwards.
    fn scale(&self) -> (f64, f64) {
        (self.length / self.width as f64, (self.max - self.min) / self.height as f64)
    }
}

/// The cubic from one key to the next, in (time, value).
pub fn sample_segment(from: &BezierKey, to: &BezierKey, steps: usize) -> Vec<(f64, f64)> {
    let p0 = from.point(Part::Key);
    let p1 = from.point(Part::Out);
    let p2 = to.point(Part::In);
    let p3 = to.point(Part::Key);
    let steps = steps.max(1);
    (0..=steps)
        .map(|index| {
            let s = index as f64 / steps as f64;
            let r = 1. - s;
            let (a, b, c, d) = (r * r * r, 3. * r * r * s, 3. * r * s * s, s * s * s);
            (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1)
        })
        .collect()
}

/// The whole curve over the clip: flat before the first key and after the last,
/// as Godot holds the end values.
pub fn sample_curve(keys: &[BezierKey], length: f64, steps: usize) -> Vec<(f64, f64)> {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return Vec::new();
    };
    let mut points = Vec::new();
    if first.time > 0. {
        points.push((0., first.value));
    }
    points.push(first.point(Part::Key));
    for pair in keys.windows(2) {
        points.extend(sample_segment(&pair[0], &pair[1], steps).into_iter().skip(1));
    }
    if last.time < length {
        points.push((length, last.value));
    }
    points
}

/// Godot draws no handles for a linear key.
pub fn shows_handles(mode: i64) -> bool {
    mode != LINEAR
}

/// The other handle once one is dragged: opposite for a mirrored key, opposite
/// with its own length for a balanced key, untouched otherwise.
pub fn follow_partner(mode: i64, dragged: [f64; 2], partner: [f64; 2]) -> [f64; 2] {
    match mode {
        MIRRORED => [-dragged[0], -dragged[1]],
        BALANCED => {
            let length = dragged[0].hypot(dragged[1]);
            if length < 1e-12 {
                return partner;
            }
            let keep = partner[0].hypot(partner[1]);
            [-dragged[0] / length * keep, -dragged[1] / length * keep]
        }
        _ => partner,
    }
}

/// What a click at a pixel lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub track: usize,
    pub key: usize,
    pub part: Part,
}

/// The nearest key or handle within a radius. The selected key's handles come
/// first, then the keys of the highlighted track, then the other curves.
pub fn hit_test(
    view: &CurveView,
    tracks: &[CurveTrack],
    selected: Option<(usize, usize)>,
    highlighted: Option<usize>,
    (x, y): (f32, f32),
    radius: f32,
) -> Option<Hit> {
    let mut best: Option<(u8, f32, Hit)> = None;
    let mut consider = |rank: u8, at: (f64, f64), hit: Hit| {
        let (px, py) = view.pixel(at);
        let distance = (px - x).hypot(py - y);
        if distance <= radius && best.is_none_or(|(r, d, _)| (rank, distance) < (r, d)) {
            best = Some((rank, distance, hit));
        }
    };
    for track in tracks {
        for (key, bezier) in track.keys.iter().enumerate() {
            if selected == Some((track.index, key)) && shows_handles(track.mode(key)) {
                for part in [Part::In, Part::Out] {
                    consider(0, bezier.point(part), Hit { track: track.index, key, part });
                }
            }
            let rank = if highlighted == Some(track.index) { 1 } else { 2 };
            consider(rank, bezier.point(Part::Key), Hit { track: track.index, key, part: Part::Key });
        }
    }
    best.map(|(_, _, hit)| hit)
}

/// Value grid lines a few dozen pixels apart: 1, 2 or 5 times a power of ten.
pub fn value_ticks(min: f64, max: f64, count: usize) -> (f64, Vec<f64>) {
    let span = max - min;
    if span.is_nan() || span <= 0. || count == 0 {
        return (1., Vec::new());
    }
    let raw = span / count as f64;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 5., 10.].into_iter().map(|factor| factor * magnitude).find(|step| *step >= raw).unwrap();
    let first = (min / step).ceil() as i64;
    let last = (max / step).floor() as i64;
    (step, (first..=last).map(|index| index as f64 * step).collect())
}

/// A value label for a grid step, with a decimal comma.
pub fn value_label(value: f64, step: f64) -> String {
    let decimals = (-step.log10().floor()).max(0.) as usize;
    let text = format!("{value:.decimals$}");
    let text = if text.trim_start_matches('-').chars().all(|c| matches!(c, '0' | '.')) {
        text.trim_start_matches('-').to_owned()
    } else {
        text
    };
    text.replace('.', ",")
}

/// A key or handle being dragged in the curve view. The view stays as it was
/// when the drag started so the curve does not rescale under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveDrag {
    pub track: usize,
    pub key: usize,
    pub part: Part,
    pub original: BezierKey,
    pub mode: i64,
    pub view: CurveView,
    pub step: f64,
    pub start: (f32, f32),
    pub current: (f32, f32),
    /// Shift keeps the drag horizontal or vertical, whichever is larger.
    pub constrain: bool,
}

impl CurveDrag {
    pub fn moved(&self) -> bool {
        (self.current.0 - self.start.0).hypot(self.current.1 - self.start.1) > DRAG_THRESHOLD
    }

    /// The key as the drag leaves it. Godot computes the saved result.
    pub fn result(&self) -> BezierKey {
        let (mut dx, mut dy) = (self.current.0 - self.start.0, self.current.1 - self.start.1);
        if self.constrain {
            if dx.abs() >= dy.abs() {
                dy = 0.;
            } else {
                dx = 0.;
            }
        }
        let (seconds_per_pixel, value_per_pixel) = self.view.scale();
        let (dt, dv) = (dx as f64 * seconds_per_pixel, -dy as f64 * value_per_pixel);
        let mut key = self.original;
        match self.part {
            Part::Key => {
                if dx != 0. {
                    let mut time = (key.time + dt).clamp(0., self.view.length);
                    // Godot lands a dragged key on the animation's step.
                    if self.step > 0. {
                        time = ((time / self.step + 0.5).floor() * self.step).clamp(0., self.view.length);
                    }
                    key.time = time;
                }
                key.value += dv;
            }
            Part::In => {
                key.in_handle = [(key.in_handle[0] + dt).min(0.), key.in_handle[1] + dv];
                key.out_handle = follow_partner(self.mode, key.in_handle, key.out_handle);
            }
            Part::Out => {
                key.out_handle = [(key.out_handle[0] + dt).max(0.), key.out_handle[1] + dv];
                key.in_handle = follow_partner(self.mode, key.out_handle, key.in_handle);
            }
        }
        key
    }
}

/// The tracks as drawn: a drag, or a released drag Godot is still applying,
/// replaces its key.
fn shown_tracks(mut tracks: Vec<CurveTrack>, drag: Option<&CurveDrag>) -> Vec<CurveTrack> {
    if let Some(drag) = drag
        && let Some(track) = tracks.iter_mut().find(|track| track.index == drag.track)
        && drag.key < track.keys.len()
    {
        track.keys[drag.key] = drag.result();
        if drag.part == Part::Key {
            track.keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        }
    }
    tracks
}

fn to_point((x, y): (f32, f32)) -> Point<Pixels> {
    point(px(x), px(y))
}

fn from_point(at: Point<Pixels>) -> (f32, f32) {
    (f32::from(at.x), f32::from(at.y))
}

impl Workbench {
    /// The drag shown on the curve: the one in progress, or the one Godot is applying.
    fn shown_drag(&self) -> Option<&CurveDrag> {
        self.animation
            .curve_drag
            .as_ref()
            .or(self.animation.curve_release.as_ref().filter(|_| self.animation.pending_keys.is_some() || self.pending_reload.is_some()))
    }

    /// A press in the curve view selects a key or a handle and starts dragging
    /// it. Elsewhere it moves the playhead, like a track row.
    fn curve_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(view), Some((_, clip))) = (self.animation.curve_view, self.animation.current()) else {
            return;
        };
        let step = clip.step;
        let tracks = curve_tracks(clip);
        let selected = match self.animation.selected.as_slice() {
            [single] => Some(*single),
            _ => None,
        };
        let at = from_point(event.position);
        let Some(hit) = hit_test(&view, &tracks, selected, self.animation.track, at, HIT_RADIUS) else {
            self.animation.scrubbing = true;
            self.scrub(event.position.x);
            return;
        };
        // Escape must reach the editor while the pointer drags.
        window.focus(&self.focus, cx);
        self.animation.track = Some(hit.track);
        if selected != Some((hit.track, hit.key)) {
            self.animation.selected = vec![(hit.track, hit.key)];
            self.request_key();
        }
        if !self.keys_editable() || self.busy() {
            return;
        }
        let track = tracks.iter().find(|track| track.index == hit.track).unwrap();
        self.animation.curve_drag = Some(CurveDrag {
            track: hit.track,
            key: hit.key,
            part: hit.part,
            original: track.keys[hit.key],
            mode: track.mode(hit.key),
            view,
            step,
            start: at,
            current: at,
            constrain: event.modifiers.shift,
        });
    }

    /// Follows the pointer. Returns false when no curve drag is in progress.
    pub(super) fn move_curve_drag(&mut self, event: &MouseMoveEvent) -> bool {
        let Some(drag) = self.animation.curve_drag.as_mut() else {
            return false;
        };
        if event.pressed_button == Some(MouseButton::Left) {
            drag.current = from_point(event.position);
            drag.constrain = event.modifiers.shift;
        } else {
            self.animation.curve_drag = None;
        }
        true
    }

    /// Escape drops the drag and leaves the key as it was.
    pub(crate) fn cancel_curve_drag(&mut self) -> bool {
        if self.animation.curve_drag.take().is_none() {
            return false;
        }
        self.status = "Déplacement de la courbe annulé.".into();
        true
    }

    /// Releasing a drag asks Godot for one edit of the key: its time and value,
    /// or one handle, which Godot reshapes as the key's handle mode says.
    pub(super) fn finish_curve_drag(&mut self) {
        let Some(drag) = self.animation.curve_drag.take() else {
            return;
        };
        if !drag.moved() || self.animation.selected != [(drag.track, drag.key)] {
            return;
        }
        let key = drag.result();
        self.animation.track = Some(drag.track);
        let sent = self.send_key_edit(
            "bezier",
            serde_json::json!({
                "part": drag.part.name(),
                "key_time": key.time,
                "key_value": key.value,
                "in_handle": key.in_handle,
                "out_handle": key.out_handle,
            }),
        );
        if sent {
            self.animation.curve_release = Some(drag);
        } else {
            self.status = "Une modification est déjà en cours.".into();
        }
    }

    /// The Bézier tracks of the clip on the left, their curves on the right,
    /// on the same time axis as the ruler.
    pub(super) fn curve_area(&self, clip: &Clip, cx: &mut Context<Self>) -> Div {
        let tracks = curve_tracks(clip);
        if tracks.is_empty() {
            return div()
                .flex_1()
                .min_h_0()
                .w_full()
                .px_3()
                .py_2()
                .text_size(theme::text(12.))
                .text_color(rgb(theme::get().muted))
                .child("Aucune courbe de Bézier dans cette animation. + Piste puis Courbe de Bézier en ajoute une.");
        }
        let highlighted = self.animation.track.filter(|track| tracks.iter().any(|curve| curve.index == *track));
        let names = tracks.iter().map(|curve| {
            let index = curve.index;
            let active = highlighted == Some(index);
            let path = clip.tracks[index].path.clone();
            div()
                .relative()
                .h(theme::tall(ROW))
                .w_full()
                .flex_none()
                .px_2()
                .flex()
                .items_center()
                .gap_2()
                .text_size(theme::text(11.))
                .cursor_pointer()
                .border_b_1()
                .border_color(rgb(theme::get().divider))
                .when(active, |row| row.bg(rgb(theme::get().panel)).border_l_2().border_color(rgb(theme::get().accent)))
                .children(self.verify_point(format!("curve-track:{index}"), cx))
                .child(theme::dot(if active || highlighted.is_none() { theme::get().warning } else { theme::get().disabled }))
                .child(div().min_w_0().truncate().child(path))
                .child(
                    div()
                        .ml_auto()
                        .flex_none()
                        .text_color(rgb(theme::get().disabled))
                        .child(format!("{} clés", curve.keys.len())),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.animation.track = Some(index);
                        this.animation.clear_keys();
                        cx.notify();
                    }),
                )
        }).collect::<Vec<_>>();
        let selected = match self.animation.selected.as_slice() {
            [single] => Some(*single),
            _ => None,
        };
        let drag = self.shown_drag().cloned();
        let frozen = drag.as_ref().map(|drag| drag.view);
        let shown = shown_tracks(tracks, drag.as_ref());
        let length = clip.length;
        let time = self.animation.time;
        let verify = self.modes.curves;
        let entity = cx.entity();
        let plot = canvas(
            {
                let shown = shown.clone();
                move |bounds: Bounds<Pixels>, _, cx: &mut gpui::App| {
                    let rect = (
                        f32::from(bounds.origin.x),
                        f32::from(bounds.origin.y) + 8.,
                        f32::from(bounds.size.width),
                        f32::from(bounds.size.height) - 16.,
                    );
                    let view = frozen.map(|view| CurveView { left: rect.0, width: rect.2.max(1.), ..view }).unwrap_or_else(|| {
                        CurveView::fit(rect, length, shown.iter().flat_map(|track| &track.keys))
                    });
                    entity.update(cx, |this, _| {
                        this.animation.curve_view = Some(view);
                        if verify {
                            for track in &shown {
                                for (key, bezier) in track.keys.iter().enumerate() {
                                    let at = to_point(view.pixel(bezier.point(Part::Key)));
                                    this.animation.verify_points.insert(format!("curve-key:{}:{key}", track.index), at);
                                    if selected == Some((track.index, key)) {
                                        for part in [Part::In, Part::Out] {
                                            let at = to_point(view.pixel(bezier.point(part)));
                                            this.animation.verify_points.insert(format!("curve-{}", part.name()), at);
                                        }
                                    }
                                }
                            }
                        }
                    });
                    view
                }
            },
            move |bounds, view, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    paint_curves(bounds, &view, &shown, highlighted, selected, drag.as_ref(), time, window, cx);
                });
            },
        )
        .absolute()
        .inset_0();
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .child(
                div()
                    .id("animation-curve-tracks")
                    .w(px(NAME_COLUMN))
                    .h_full()
                    .flex_none()
                    .overflow_y_scroll()
                    .border_r_1()
                    .border_color(rgb(theme::get().border))
                    .children(names),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .bg(rgb(theme::get().field))
                    .child(plot)
                    .children(self.point_of("curves:plot".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            this.curve_mouse_down(event, window, cx);
                            cx.notify();
                        }),
                    ),
            )
    }
}

pub(crate) fn stroke(points: impl IntoIterator<Item = (f32, f32)>, width: f32, color: u32, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(width));
    let mut count = 0;
    for at in points {
        if count == 0 {
            path.move_to(to_point(at));
        } else {
            path.line_to(to_point(at));
        }
        count += 1;
    }
    if count > 1
        && let Ok(path) = path.build()
    {
        window.paint_path(path, rgb(color));
    }
}

fn label(text: String, at: (f32, f32), color: u32, window: &mut Window, cx: &mut gpui::App) {
    let mut run = window.text_style().to_run(text.len());
    run.color = rgb(color).into();
    let line = window.text_system().shape_line(text.into(), px(10.), &[run], None);
    let _ = line.paint(to_point(at), px(12.), TextAlign::Left, None, window, cx);
}

pub(crate) fn marker(at: (f32, f32), size_px: f32, round: bool, color: u32, border: u32, window: &mut Window) {
    let bounds = Bounds::new(to_point((at.0 - size_px / 2., at.1 - size_px / 2.)), size(px(size_px), px(size_px)));
    let radius = if round { size_px / 2. } else { 2. };
    window.paint_quad(quad(bounds, px(radius), rgb(color), px(1.), rgb(border), Default::default()));
}

#[allow(clippy::too_many_arguments)]
fn paint_curves(
    bounds: Bounds<Pixels>,
    view: &CurveView,
    tracks: &[CurveTrack],
    highlighted: Option<usize>,
    selected: Option<(usize, usize)>,
    drag: Option<&CurveDrag>,
    time: f64,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let (left, top) = from_point(bounds.origin);
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    // Grid: values every few dozen pixels, times as on the ruler.
    let (step, ticks) = value_ticks(view.min, view.max, ((view.height / 32.) as usize).max(2));
    for value in ticks {
        let y = view.y(value);
        let color = if value.abs() < step * 1e-6 { theme::get().border } else { theme::get().divider };
        window.paint_quad(fill(Bounds::new(to_point((left, y)), size(px(width), px(1.))), rgb(color)));
        // Labels sit above their line, or below it at the top edge.
        let label_y = if y - 12. < top { y + 1. } else { y - 12. };
        label(value_label(value, step), (left + 3., label_y), theme::get().disabled, window, cx);
    }
    let time_step = tick_step(view.length);
    for index in 0..=((view.length / time_step) as usize).min(60) {
        let x = view.x(index as f64 * time_step);
        window.paint_quad(fill(Bounds::new(to_point((x, top)), size(px(1.), px(height))), rgb(theme::get().divider)));
    }
    let head = view.x(time.clamp(0., view.length));
    window.paint_quad(fill(Bounds::new(to_point((head, top)), size(px(1.), px(height))), rgb(theme::get().accent)));
    // Other curves first, the highlighted one on top.
    let mut order: Vec<&CurveTrack> = tracks.iter().collect();
    order.sort_by_key(|track| highlighted == Some(track.index));
    for track in &order {
        let bright = highlighted.is_none_or(|index| index == track.index);
        let points = sample_curve(&track.keys, view.length, SEGMENT_SAMPLES);
        stroke(points.into_iter().map(|at| view.pixel(at)), if bright { 2. } else { 1. }, if bright { theme::get().warning } else { theme::get().disabled }, window);
    }
    for track in &order {
        let bright = highlighted.is_none_or(|index| index == track.index);
        for (key, bezier) in track.keys.iter().enumerate() {
            let at = view.pixel(bezier.point(Part::Key));
            if selected == Some((track.index, key)) {
                if shows_handles(track.mode(key)) {
                    for part in [Part::In, Part::Out] {
                        let tip = view.pixel(bezier.point(part));
                        stroke([at, tip], 1., theme::get().muted, window);
                        marker(tip, 7., true, theme::get().accent_text, theme::get().field, window);
                    }
                }
                marker(at, 10., false, theme::get().accent, theme::get().text, window);
            } else {
                marker(at, 8., false, if bright { theme::get().warning } else { theme::get().disabled }, theme::get().field, window);
            }
        }
    }
    // The dragged key's time and value, next to the pointer.
    if let Some(drag) = drag {
        let key = drag.result();
        let text = match drag.part {
            Part::Key => format!("{} s · {}", seconds(key.time), value_label(key.value, 0.001)),
            Part::In => format!("← {} s · {}", seconds(key.in_handle[0]), value_label(key.in_handle[1], 0.001)),
            Part::Out => format!("→ {} s · {}", seconds(key.out_handle[0]), value_label(key.out_handle[1], 0.001)),
        };
        let at = view.pixel(key.point(drag.part));
        let x = if at.0 + 150. > left + width { at.0 - 150. } else { at.0 + 10. };
        let y = (at.1 - 20.).clamp(top, top + height - 12.);
        label(text, (x, y), theme::get().text, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(time: f64, value: f64) -> BezierKey {
        BezierKey::new(time, [value, -0.25, 0., 0.25, 0.])
    }

    fn view() -> CurveView {
        CurveView { left: 100., top: 50., width: 400., height: 200., length: 2., min: -1., max: 1. }
    }

    #[test]
    fn maps_time_and_value_to_pixels_and_back() {
        let view = view();
        assert_eq!(view.pixel((0., 1.)), (100., 50.));
        assert_eq!(view.pixel((2., -1.)), (500., 250.));
        assert_eq!(view.pixel((1., 0.)), (300., 150.));
        assert!((view.time_at(200.) - 0.5).abs() < 1e-9);
        assert!((view.value_at(100.) - 0.5).abs() < 1e-9);
        for (time, value) in [(0.3, -0.7), (1.9, 0.25)] {
            let (x, y) = view.pixel((time, value));
            assert!((view.time_at(x) - time).abs() < 1e-5 && (view.value_at(y) - value).abs() < 1e-5);
        }
    }

    #[test]
    fn fits_values_and_handles_with_a_margin() {
        let keys = [key(0., -1.), BezierKey::new(1., [3., -0.25, 1., 0.25, 0.])];
        let view = CurveView::fit((0., 0., 300., 100.), 1.7, &keys);
        // Values from -1 to 4 (the in handle's tip), with 15 % of margin.
        assert!((view.min + 1.75).abs() < 1e-9 && (view.max - 4.75).abs() < 1e-9, "{view:?}");
        assert_eq!(view.length, 1.7);
        let flat = CurveView::fit((0., 0., 300., 100.), 1., &[key(0., -1.), key(1., -1.)]);
        assert_eq!((flat.min, flat.max), (-1.5, -0.5));
        let empty = CurveView::fit((0., 0., 300., 100.), 1., &[]);
        assert_eq!((empty.min, empty.max), (-1., 1.));
    }

    #[test]
    fn samples_cubic_segments_and_holds_the_ends() {
        let (a, b) = (key(0.5, 0.), key(1.5, 1.));
        let segment = sample_segment(&a, &b, 4);
        assert_eq!(segment.len(), 5);
        assert_eq!(segment[0], (0.5, 0.));
        assert_eq!(segment[4], (1.5, 1.));
        // Flat handles: the middle of the cubic is halfway in time and value.
        assert!((segment[2].0 - 1.).abs() < 1e-9 && (segment[2].1 - 0.5).abs() < 1e-9, "{segment:?}");
        // An eased start stays below the straight line.
        assert!(segment[1].1 < 0.25);
        let curve = sample_curve(&[a, b], 2., 4);
        assert_eq!(curve.first(), Some(&(0., 0.)));
        assert_eq!(curve.last(), Some(&(2., 1.)));
        assert_eq!(curve.len(), 1 + 5 + 1);
        assert!(sample_curve(&[], 2., 4).is_empty());
        assert_eq!(sample_curve(&[key(0., 3.)], 1., 4), [(0., 3.), (1., 3.)]);
    }

    #[test]
    fn hits_handles_of_the_selected_key_before_keys() {
        let view = view();
        let tracks = [
            CurveTrack { index: 2, keys: vec![key(0., 0.), key(1., 0.5)], modes: vec![0, 0] },
            CurveTrack { index: 5, keys: vec![key(1., 0.52)], modes: vec![1] },
        ];
        let (x, y) = view.pixel((1., 0.5));
        assert_eq!(hit_test(&view, &tracks, None, Some(2), (x + 3., y), 7.), Some(Hit { track: 2, key: 1, part: Part::Key }));
        // Both keys are in reach: the highlighted track wins.
        assert_eq!(hit_test(&view, &tracks, None, Some(5), (x, y - 1.), 7.), Some(Hit { track: 5, key: 0, part: Part::Key }));
        let (hx, hy) = view.pixel((0.75, 0.5));
        assert_eq!(hit_test(&view, &tracks, None, Some(2), (hx, hy), 7.), None, "handles of unselected keys are hidden");
        assert_eq!(hit_test(&view, &tracks, Some((2, 1)), Some(2), (hx + 2., hy), 7.), Some(Hit { track: 2, key: 1, part: Part::In }));
        let (ox, oy) = view.pixel((1.25, 0.5));
        assert_eq!(hit_test(&view, &tracks, Some((2, 1)), Some(2), (ox, oy), 7.), Some(Hit { track: 2, key: 1, part: Part::Out }));
        // A linear key has no handles to grab.
        assert_eq!(hit_test(&view, &tracks, Some((5, 0)), Some(5), view.pixel((1.25, 0.52)), 7.), None);
        assert_eq!(hit_test(&view, &tracks, None, None, (300., 240.), 7.), None);
    }

    #[test]
    fn partner_handles_follow_mirrored_and_balanced_keys() {
        assert_eq!(follow_partner(3, [0.5, 0.2], [-0.25, 0.]), [-0.5, -0.2]);
        assert_eq!(follow_partner(0, [0.5, 0.2], [-0.25, 0.]), [-0.25, 0.]);
        let balanced = follow_partner(2, [0.3, 0.4], [-1., 0.]);
        assert!((balanced[0] + 0.6).abs() < 1e-9 && (balanced[1] + 0.8).abs() < 1e-9, "{balanced:?}");
        assert_eq!(follow_partner(2, [0., 0.], [-1., 0.]), [-1., 0.]);
    }

    #[test]
    fn drags_keys_onto_the_step_and_handles_with_their_partner() {
        let mut drag = CurveDrag {
            track: 0,
            key: 1,
            part: Part::Key,
            original: key(1., 0.),
            mode: 3,
            view: view(),
            step: 0.1,
            start: (300., 150.),
            current: (300., 150.),
            constrain: false,
        };
        assert!(!drag.moved());
        drag.current = (321., 130.);
        assert!(drag.moved());
        let moved = drag.result();
        // 21 px is 0.105 s, which lands on 1.1 s. 20 px up is 0.2.
        assert!((moved.time - 1.1).abs() < 1e-9 && (moved.value - 0.2).abs() < 1e-6, "{moved:?}");
        assert_eq!(moved.in_handle, [-0.25, 0.]);
        drag.constrain = true;
        assert_eq!(drag.result().value, 0., "shift keeps the larger, horizontal move");
        drag.constrain = false;
        drag.current = (300., 110.);
        assert_eq!(drag.result().time, 1., "a vertical drag keeps the time");
        drag.part = Part::Out;
        drag.start = view().pixel((1.25, 0.));
        drag.current = (drag.start.0 + 50., drag.start.1 - 20.);
        let handled = drag.result();
        assert!((handled.out_handle[0] - 0.5).abs() < 1e-6 && (handled.out_handle[1] - 0.2).abs() < 1e-6);
        assert!((handled.in_handle[0] + 0.5).abs() < 1e-6 && (handled.in_handle[1] + 0.2).abs() < 1e-6, "mirrored");
        assert_eq!((handled.time, handled.value), (1., 0.));
        drag.part = Part::In;
        drag.mode = 0;
        drag.start = view().pixel((0.75, 0.));
        drag.current = (drag.start.0 + 200., drag.start.1);
        let clamped = drag.result();
        assert_eq!(clamped.in_handle[0], 0., "an in handle cannot pass its key");
        assert_eq!(clamped.out_handle, [0.25, 0.]);
    }

    #[test]
    fn labels_value_grid_lines() {
        let (step, ticks) = value_ticks(-1.5, -0.5, 4);
        assert_eq!(step, 0.5);
        assert_eq!(ticks, [-1.5, -1., -0.5]);
        let (step, ticks) = value_ticks(0., 7., 3);
        assert_eq!((step, ticks.len()), (5., 2));
        assert!(value_ticks(1., 1., 3).1.is_empty());
        assert_eq!(value_label(-0.5, 0.5), "-0,5");
        assert_eq!(value_label(-0.0, 0.2), "0,0");
        assert_eq!(value_label(10., 5.), "10");
        assert_eq!(value_label(-0.81234, 0.001), "-0,812");
    }
}
