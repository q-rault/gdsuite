//! What a person cannot reach or read in the window as it is drawn. It asks
//! GPUI itself: where each named control is, what clips it, which one takes a
//! click at a point, and whether the wheel brings the hidden part into view.

use super::ink::{Loss, Words};
use crate::headless::Host;
use crate::session::numbers;
use gpui::{Bounds, Hitbox, MouseButton, Pixels, Point, Render, ScrollDelta, ScrollEvent, point, px};
use std::collections::{BTreeMap, BTreeSet};

/// A window whose controls have names.
pub(crate) trait Named: Render + Sized + 'static {
    /// Every named control of the last frame.
    fn controls(&mut self) -> &mut BTreeMap<String, Hitbox>;

    /// The parts of the window, to say where something is.
    fn parts(&self) -> Vec<(String, Bounds<Pixels>)> {
        Vec::new()
    }

    /// Where a native view hides all that the window draws.
    fn native(&self) -> Option<Bounds<Pixels>> {
        None
    }

    /// Whether `cover` is a part of this control, so that it takes clicks there
    /// without hiding it. Only what is written here is excused: a name says nothing.
    fn own_part(_control: &str, _cover: &str) -> bool {
        false
    }

    /// Whether a text there is the user's, such as the name of a file: it can
    /// be of any length, so it may be shortened. `place` is a control or a part.
    fn own_text(&self, _place: &str, _text: &str) -> bool {
        false
    }
}

/// The names of dialogs, menus and dropdowns themselves start with this.
pub(crate) const FLOATING: &str = "floating:";

/// Less than this is not seen.
const SLACK: f32 = 1.;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Kind {
    OffScreen,
    TooLarge,
    Hidden,
    Covered,
    BehindView,
    Cut,
    Squashed,
    TextCut,
    TextShortened,
    NotOpened,
    DeadArrow,
}

impl Kind {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::OffScreen => "off screen",
            Self::TooLarge => "larger than the window",
            Self::Hidden => "hidden",
            Self::Covered => "covered",
            Self::BehindView => "behind the 3D view",
            Self::Cut => "cut",
            Self::Squashed => "squashed",
            Self::TextCut => "text cut",
            Self::TextShortened => "text shortened",
            Self::NotOpened => "does not open",
            Self::DeadArrow => "stops too early",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Problem {
    pub(crate) control: String,
    pub(crate) kind: Kind,
    /// Something cannot be used or read, rather than being only ugly.
    pub(crate) serious: bool,
    /// What covers or cuts it, and what is left.
    pub(crate) detail: String,
    pub(crate) bounds: Bounds<Pixels>,
}

/// One frame.
pub(crate) struct Look {
    pub(crate) controls: BTreeMap<String, Hitbox>,
    pub(crate) words: Vec<Words>,
    screen: Bounds<Pixels>,
    native: Option<Bounds<Pixels>>,
    parts: Vec<(String, Bounds<Pixels>)>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    fn words(self) -> &'static str {
        match self {
            Self::Left => "on the left",
            Self::Right => "on the right",
            Self::Top => "at the top",
            Self::Bottom => "at the bottom",
        }
    }

    /// How far `whole` goes past `clip` on this side.
    fn past(self, whole: Bounds<Pixels>, clip: Bounds<Pixels>) -> f32 {
        f32::from(match self {
            Self::Left => clip.left() - whole.left(),
            Self::Right => whole.right() - clip.right(),
            Self::Top => clip.top() - whole.top(),
            Self::Bottom => whole.bottom() - clip.bottom(),
        })
    }

    fn across(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// How far `to` is from `from` towards this side.
    fn towards(self, from: Point<Pixels>, to: Point<Pixels>) -> f32 {
        f32::from(match self {
            Self::Left => from.x - to.x,
            Self::Right => to.x - from.x,
            Self::Top => from.y - to.y,
            Self::Bottom => to.y - from.y,
        })
    }

    /// The turn of the wheel that brings this much of the hidden part in.
    fn wheel(self, by: f32) -> Point<Pixels> {
        let by = px(by);
        match self {
            Self::Left => point(by, px(0.)),
            Self::Right => point(-by, px(0.)),
            Self::Top => point(px(0.), by),
            Self::Bottom => point(px(0.), -by),
        }
    }
}

/// For points all over a control, whether something else takes a click there, and its name.
type Covers = Vec<Option<Option<String>>>;

#[derive(Default)]
struct Scrolls {
    /// How far the area behind each clip scrolls to each side: what was asked, and what it gave.
    areas: BTreeMap<([i32; 4], Side), (f32, f32)>,
    /// The controls out of their area that the wheel brings in, and from which side.
    strays: BTreeSet<(String, Side)>,
    /// The places of the texts whose end on this side the wheel brings in.
    words: BTreeSet<([i32; 4], Side)>,
}

impl Scrolls {
    /// Whether the wheel shows the end of this text, which goes `past` its box.
    fn shows(&self, words: &Words, side: Side, past: f32) -> bool {
        self.words.contains(&(numbers(words.bounds), side)) || words.whole.is_some() && reached(self, words.clip, side, past)
    }
}

fn area(bounds: Bounds<Pixels>) -> f32 {
    f32::from(bounds.size.width).max(0.) * f32::from(bounds.size.height).max(0.)
}

fn same(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    Side::ALL.into_iter().all(|side| side.past(a, b).abs() < SLACK)
}

fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    Side::ALL.into_iter().all(|side| side.past(inner, outer) <= SLACK)
}

impl Look {
    /// Where a part of the window is.
    pub(crate) fn place(&self, part: &str) -> Option<Bounds<Pixels>> {
        self.parts.iter().find(|(name, _)| name == part).map(|(_, bounds)| *bounds)
    }

    /// The part of the window at this place, such as a panel.
    pub(crate) fn part(&self, at: Point<Pixels>) -> Option<&str> {
        self.parts.iter().filter(|(_, bounds)| bounds.contains(&at)).min_by(|(_, a), (_, b)| area(*a).total_cmp(&area(*b))).map(|(name, _)| name.as_str())
    }

    /// The smallest named control around a text.
    fn owner(&self, words: &Words) -> Option<(&String, &Hitbox)> {
        let seen = words.bounds.intersect(&words.clip).center();
        let around = |hitbox: &Hitbox| hitbox.bounds.intersect(&hitbox.content_mask.bounds).contains(&seen);
        self.controls.iter().filter(|(_, hitbox)| around(hitbox)).min_by(|(_, a), (_, b)| area(a.bounds).total_cmp(&area(b.bounds)))
    }

    /// What clips on this side: the window, a named control, or a box in a part of the window.
    fn cutter(&self, clip: Bounds<Pixels>, side: Side) -> String {
        if side.past(self.screen, clip).abs() < SLACK {
            return "the window".into();
        }
        let named = self.controls.iter().filter(|(_, hitbox)| inside(clip, hitbox.bounds) && side.past(hitbox.bounds, clip).abs() <= 2. * SLACK);
        if let Some((name, _)) = named.min_by(|(_, a), (_, b)| area(a.bounds).total_cmp(&area(b.bounds))) {
            return name.clone();
        }
        let part = self.part(clip.center()).map(|part| format!(" of {part}")).unwrap_or_default();
        format!("a box{part} at {:?}", numbers(clip))
    }

    /// Whether these controls are there, and were not before. The first one
    /// must show; `problems` tells whether the others can be reached.
    pub(crate) fn opened(&self, base: &Self, shows: &[String]) -> Result<(), String> {
        for (index, name) in shows.iter().enumerate() {
            if base.controls.contains_key(name) {
                return Err(format!("{name} was already there"));
            }
            let seen = |hitbox: &Hitbox| area(hitbox.bounds.intersect(&hitbox.content_mask.bounds).intersect(&self.screen)) > 0.;
            if !self.controls.get(name).is_some_and(|hitbox| index > 0 || seen(hitbox)) {
                return Err(format!("{name} does not show"));
            }
        }
        Ok(())
    }

    /// The names of the controls in this part of the window, or in none.
    pub(crate) fn names_in(&self, part: Option<&str>) -> Vec<String> {
        let place = |hitbox: &Hitbox| self.part(hitbox.content_mask.bounds.intersect(&self.screen).center());
        self.controls.iter().filter(|(_, hitbox)| place(hitbox) == part).map(|(name, _)| name.clone()).collect()
    }

    /// Whether something of this part of the window is drawn.
    pub(crate) fn draws(&self, part: &str) -> bool {
        let text = |words: &Words| self.part(words.bounds.intersect(&words.clip).center()) == Some(part);
        !self.names_in(Some(part)).is_empty() || self.words.iter().any(text)
    }

    /// Without what was already there before a menu or a dialog opened: it may cover the rest.
    pub(crate) fn since(&self, base: &Self) -> Self {
        let kept = |name: &String, hitbox: &Hitbox| base.controls.get(name).is_none_or(|before| !same(before.bounds, hitbox.bounds));
        let old = |words: &Words| base.words.iter().any(|before| before.seen == words.seen && same(before.bounds, words.bounds));
        Self {
            controls: self.controls.iter().filter(|(name, hitbox)| kept(name, hitbox)).map(|(name, hitbox)| (name.clone(), hitbox.clone())).collect(),
            words: self.words.iter().filter(|words| !old(words)).cloned().collect(),
            parts: self.parts.clone(),
            ..*self
        }
    }
}

impl<V: Named> Host<V> {
    pub(crate) fn act<R>(&mut self, act: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> R) -> R {
        self.cx.update_window(self.window.into(), |_, window, cx| act(window, cx)).expect("the window is open")
    }

    fn probe(&mut self, name: &str) -> Result<Hitbox, String> {
        self.draw();
        self.root.update(&mut self.cx, |view, _| {
            view.controls().get(name).cloned().ok_or_else(|| {
                let near: Vec<_> = view.controls().keys().filter(|key| key.to_lowercase().contains(&name.to_lowercase())).take(8).collect();
                format!("{name} is not drawn. Near: {near:?}")
            })
        })
    }

    /// What a hand can do only: a control that is cut or covered is refused.
    pub(crate) fn click(&mut self, name: &str, button: MouseButton) -> Result<(), String> {
        let hitbox = self.probe(name)?;
        let seen = hitbox.bounds.intersect(&hitbox.content_mask.bounds);
        let position = seen.center();
        if seen.is_empty() || !self.act(|window, _| hitbox.is_hovered_at(position, window)) {
            return Err(format!("{name} cannot be clicked: hidden or covered at {position:?}"));
        }
        self.act(|window, cx| {
            let down = gpui::MouseDownEvent { button, position, click_count: 1, ..Default::default() };
            window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
        });
        // The press may have closed the window.
        if self.open() {
            self.act(|window, cx| {
                let up = gpui::MouseUpEvent { button, position, click_count: 1, ..Default::default() };
                window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
            });
        }
        Ok(())
    }

    /// Takes one control with the mouse and leaves it on another one.
    pub(crate) fn drag(&mut self, from: &str, to: &str) -> Result<(), String> {
        let end = self.hold(from, to)?;
        self.drop(end);
        Ok(())
    }

    /// Lets go of what the mouse holds.
    pub(crate) fn drop(&mut self, position: gpui::Point<gpui::Pixels>) {
        self.act(|window, cx| {
            let up = gpui::MouseUpEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() };
            window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
        });
    }

    /// Takes one control with the mouse, and brings it over another one: the place where it is.
    pub(crate) fn hold(&mut self, from: &str, to: &str) -> Result<gpui::Point<gpui::Pixels>, String> {
        let mut center = |name: &str| {
            let hitbox = self.probe(name)?;
            let seen = hitbox.bounds.intersect(&hitbox.content_mask.bounds);
            if seen.is_empty() || !self.act(|window, _| hitbox.is_hovered_at(seen.center(), window)) {
                return Err(format!("{name} cannot be reached: hidden or covered at {:?}", seen.center()));
            }
            Ok(seen.center())
        };
        let (start, end) = (center(from)?, center(to)?);
        let button = MouseButton::Left;
        self.act(|window, cx| {
            let down = gpui::MouseDownEvent { button, position: start, click_count: 1, ..Default::default() };
            window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
        });
        // A drag starts after a few pixels, and the control under it is found when it moves again.
        for position in [start + (end - start) / 2., end, end] {
            self.act(|window, cx| {
                let moved = gpui::MouseMoveEvent { position, pressed_button: Some(button), ..Default::default() };
                window.dispatch_event(gpui::PlatformInput::MouseMove(moved), cx);
            });
            self.draw();
        }
        Ok(end)
    }

    pub(crate) fn draw(&mut self) {
        self.root.update(&mut self.cx, |view, _| view.controls().clear());
        for _ in 0..2 {
            self.act(|window, cx| window.draw(cx).clear(cx));
        }
    }

    pub(crate) fn look(&mut self) -> Look {
        self.draw();
        let ink = self.ink.clone().expect("this window keeps its text");
        let (words, screen) = self.act(|window, _| (ink.words(window), Bounds::new(Point::default(), window.viewport_size())));
        self.root.update(&mut self.cx, |view, _| Look { controls: view.controls().clone(), words, screen, native: view.native(), parts: view.parts() })
    }

    /// What is wrong in this frame, or only in what it adds to `base`. The
    /// window is as it was afterwards: what scrolled is scrolled back.
    pub(crate) fn problems(&mut self, look: &Look, base: Option<&Look>) -> Vec<Problem> {
        let new = base.map(|base| look.since(base));
        let checked = new.as_ref().unwrap_or(look);
        // Before the wheel turns: that draws other frames.
        let opened: Vec<_> = checked.controls.iter().filter(|(name, _)| base.is_some() && name.starts_with(FLOATING)).map(|(_, hitbox)| hitbox.bounds).collect();
        let covers: Vec<_> = checked.controls.iter().map(|(name, hitbox)| self.covers(name, hitbox, look, &opened)).collect();
        let mut scrolls = Scrolls::default();
        self.scroll_to_controls(checked, &mut scrolls);
        let mut problems = Vec::new();
        for ((name, hitbox), covers) in checked.controls.iter().zip(covers) {
            problems.extend(problem_of(name, hitbox, covers, look, &scrolls));
        }
        self.scroll_to_words(checked, &mut scrolls);
        self.problems_of_words(checked, look, &scrolls, &mut problems);
        problems
    }

    /// The wheel or a command also reaches what a row hides, and proves nothing
    /// of its arrows. So this clicks on each until its end shows, for the rows
    /// that `wanted` takes, then puts the row back.
    pub(crate) fn dead_arrows(&mut self, look: &Look, mut wanted: impl FnMut(&str) -> bool) -> Vec<Problem> {
        let mut problems = Vec::new();
        for (name, left) in &look.controls {
            let Some(row) = name.strip_prefix("strip:").and_then(|name| name.strip_suffix(":left")) else { continue };
            let level = |place: Bounds<Pixels>| place.top() < left.bounds.bottom() && place.bottom() > left.bounds.top();
            // The row ends where its first arrow starts.
            let inside = |hitbox: &Hitbox| (f32::from(hitbox.content_mask.bounds.right() - left.bounds.left())).abs() < 2. && level(hitbox.bounds);
            let entries: Vec<_> = look.controls.iter().filter(|(_, hitbox)| inside(hitbox)).collect();
            let Some((first, start)) = entries.first() else { continue };
            if !wanted(row) {
                continue;
            }
            let clip = start.content_mask.bounds;
            for (side, end) in [(Side::Right, "right"), (Side::Left, "left")] {
                let arrow = format!("strip:{row}:{end}");
                // A row has fewer entries than this, and each click shows a part of one at least.
                for _ in 0..60 {
                    let before = self.places();
                    let hidden = entries.iter().filter_map(|(name, _)| Some((*name, side.past(*before.get(*name)?, clip)))).max_by(|a, b| a.1.total_cmp(&b.1));
                    let Some((farthest, past)) = hidden.filter(|(_, past)| *past > SLACK * 2.) else { break };
                    let clicked = self.click(&arrow, MouseButton::Left);
                    self.draw();
                    let moved = self.places().get(farthest).map_or(0., |after| side.past(before[farthest], *after));
                    if clicked.is_err() || moved <= 0. {
                        let detail = format!("{farthest} stays {} px out of its row", past.round());
                        problems.push(Problem { control: arrow.clone(), kind: Kind::DeadArrow, serious: true, detail, bounds: left.bounds });
                        break;
                    }
                }
            }
            if let Some(now) = self.places().get(*first) {
                let back = f32::from(start.bounds.left() - now.left());
                self.wheel(clip.center(), Side::Left.wheel(back));
            }
        }
        problems
    }

    /// Turns the wheel over each area that hides a part of a control, and keeps how far it went.
    fn scroll_to_controls(&mut self, look: &Look, scrolls: &mut Scrolls) {
        let mut farthest = BTreeMap::<_, (f32, &String, Bounds<Pixels>)>::new();
        let mut strays = Vec::new();
        for (name, hitbox) in &look.controls {
            let clip = hitbox.content_mask.bounds.intersect(&look.screen);
            if let Some(side) = stray(hitbox.bounds, clip) {
                strays.push((name, side));
                continue;
            }
            for side in Side::ALL {
                let past = side.past(hitbox.bounds, clip);
                if past > SLACK && farthest.get(&(numbers(clip), side)).is_none_or(|(most, ..)| past > *most) {
                    farthest.insert((numbers(clip), side), (past, name, clip));
                }
            }
        }
        for ((key, side), (past, name, clip)) in farthest {
            let from = look.controls[name].bounds.center();
            let at = |x: f32, y: f32| point(clip.left() + clip.size.width * x, clip.top() + clip.size.height * y);
            // Something in the area may keep the wheel for itself.
            let gone = [nearest(clip, from), clip.center(), at(0.2, 0.2), at(0.8, 0.2), at(0.2, 0.8)].into_iter().find_map(|at| {
                let gone = self.wheel_and_back(at, side, past, look, |host| {
                    let area = |hitbox: &&Hitbox| numbers(hitbox.content_mask.bounds.intersect(&look.screen)) == key;
                    let after = host.places();
                    // A list may no longer draw the farthest one.
                    let of = |name: &String| Some(side.past(look.controls[name].bounds, *after.get(name)?));
                    of(name).unwrap_or_else(|| look.controls.iter().filter(|(_, hitbox)| area(hitbox)).filter_map(|(name, _)| of(name)).fold(0., f32::max))
                });
                (gone > 0.).then_some(gone)
            });
            scrolls.areas.insert((key, side), (past, gone.unwrap_or(0.)));
        }
        self.scroll_to_strays(look, strays, scrolls);
    }

    /// A control in a box that itself is out of its area says nothing about
    /// that area: the wheel turns over what shows next to it.
    fn scroll_to_strays(&mut self, look: &Look, mut strays: Vec<(&String, Side)>, scrolls: &mut Scrolls) {
        let middle = |name: &String| look.controls[name].bounds.center();
        while let Some(&(target, side)) = strays.iter().max_by(|(a, side), (b, other)| side.towards(Point::default(), middle(a)).total_cmp(&other.towards(Point::default(), middle(b)))) {
            let bounds = look.controls[target].bounds;
            let beside = |seen: Bounds<Pixels>| {
                if side.across() { seen.top() < bounds.bottom() && seen.bottom() > bounds.top() } else { seen.left() < bounds.right() && seen.right() > bounds.left() }
            };
            let shown = look.controls.values().map(|hitbox| hitbox.bounds.intersect(&hitbox.content_mask.bounds).intersect(&look.screen));
            // An area may show nothing that has a name.
            let areas = look.controls.values().map(|hitbox| hitbox.content_mask.bounds.intersect(&look.screen));
            let shown = shown.chain(areas).chain(look.parts.iter().map(|(_, bounds)| *bounds));
            let mut near: Vec<_> = shown.filter(|seen| area(*seen) > 0. && beside(*seen)).map(|seen| nearest(seen, bounds.center())).filter(|at| side.towards(*at, bounds.center()) > 0.).collect();
            near.sort_by(|a, b| side.towards(*a, bounds.center()).total_cmp(&side.towards(*b, bounds.center())));
            near.dedup();
            let mut brought = Vec::new();
            for at in near.into_iter().take(8) {
                let past = side.towards(at, bounds.center());
                self.wheel_and_back(at, side, past, look, |host| {
                    let after = host.root.update(&mut host.cx, |view, _| view.controls().clone());
                    for (name, other) in &strays {
                        let Some(now) = after.get(*name) else { continue };
                        let gone = side.past(look.controls[*name].bounds, now.bounds);
                        let shows = area(now.bounds.intersect(&now.content_mask.bounds)) > 0.;
                        if *other == side && gone > 0. && (shows || side.towards(at, middle(name)) <= gone + SLACK) {
                            brought.push((*name).clone());
                        }
                    }
                });
                if brought.contains(target) {
                    break;
                }
            }
            strays.retain(|(name, other)| *name != target && !(*other == side && brought.contains(name)));
            scrolls.strays.extend(brought.into_iter().map(|name| (name, side)));
        }
    }

    fn places(&mut self) -> BTreeMap<String, Bounds<Pixels>> {
        self.root.update(&mut self.cx, |view, _| view.controls().iter().map(|(name, hitbox)| (name.clone(), hitbox.bounds)).collect())
    }

    /// Reads something once the wheel has turned, then turns it back by what it moved.
    fn wheel_and_back<R>(&mut self, at: Point<Pixels>, side: Side, by: f32, look: &Look, read: impl FnOnce(&mut Self) -> R) -> R {
        self.wheel(at, side.wheel(by));
        let read = read(self);
        let after = self.places();
        // Up or down, the wheel also moves a row that only goes left and right.
        let aside = match side {
            Side::Top => Side::Left,
            Side::Bottom => Side::Right,
            across => across,
        };
        let moved = |name: &String, hitbox: &Hitbox| after.get(name).map(|after| side.past(hitbox.bounds, *after).max(aside.past(hitbox.bounds, *after)));
        let gone = look.controls.iter().filter_map(|(name, hitbox)| moved(name, hitbox)).fold(0., f32::max);
        if gone > 0. {
            self.wheel(at, side.wheel(-gone));
        }
        read
    }

    /// The same for the texts, where no control told it. A text that cannot be
    /// told from its letters is followed by itself: how much of it is hidden is a guess.
    fn scroll_to_words(&mut self, look: &Look, scrolls: &mut Scrolls) {
        let mut cut: Vec<_> = look.words.iter().filter(|words| words.loss == Some(Loss::Clipped)).flat_map(|words| [Side::Left, Side::Right].into_iter().zip(words.past).map(move |(side, past)| (words, side, past))).filter(|(.., past)| *past > 0.).collect();
        // The farthest one of a row speaks for the others.
        cut.sort_by(|(.., a), (.., b)| b.total_cmp(a));
        for (words, side, past) in cut {
            if scrolls.shows(words, side, past) || !self.scroll_to_text(words, side) {
                continue;
            }
            scrolls.words.insert((numbers(words.bounds), side));
            if words.whole.is_some() {
                scrolls.areas.insert((numbers(words.clip), side), (past, past));
            }
        }
    }

    /// Whether the wheel brings in the end of a text that is cut on this side.
    /// The row is then as it was.
    fn scroll_to_text(&mut self, words: &Words, side: Side) -> bool {
        let ink = self.ink.clone().expect("this window keeps its text");
        let index = usize::from(side == Side::Right);
        let at = nearest(words.clip, words.bounds.center());
        let mut frame = self.act(|window, _| ink.words(window));
        let Some(mut now) = frame.iter().find(|other| other.seen == words.seen && same(other.bounds, words.bounds)).cloned() else { return false };
        let (mut gone, mut whole) = (0., false);
        // Short steps: a text that goes past the other end of its row is lost.
        for _ in 0..60 {
            // More than it lacks: a letter that was hidden after a space shows too.
            let step = (now.past[index] + now.font_size()).min((f32::from(words.clip.size.width) / 2.).max(48.));
            let before = self.places();
            self.wheel(at, side.wheel(step));
            let after = self.act(|window, _| ink.words(window));
            let Some((by, next)) = now.follow(&frame, &after, side == Side::Right, step) else {
                // It did not move, or only the controls tell how far.
                let places = self.places();
                gone += before.iter().filter_map(|(name, bounds)| Some(side.past(*bounds, *places.get(name)?))).fold(0., f32::max);
                break;
            };
            // Places are rounded to the pixels of the screen, not what the wheel did.
            gone += if (by - step).abs() < SLACK { step } else { by };
            (frame, now) = (after, next);
            if now.past[index] == 0. {
                whole = true;
                break;
            }
        }
        if gone > 0. {
            self.wheel(at, side.wheel(-gone));
        }
        whole
    }

    fn wheel(&mut self, at: Point<Pixels>, by: Point<Pixels>) {
        self.act(|window, cx| {
            let event = ScrollEvent { position: at, delta: ScrollDelta::Pixels(by), ..Default::default() };
            window.dispatch_event(gpui::PlatformInput::Scroll(event), cx);
        });
        self.draw();
    }

    /// Its own parts, such as the cross of a tab, do not cover it. Neither
    /// does what was just `opened` over it.
    fn covers(&mut self, name: &str, hitbox: &Hitbox, look: &Look, opened: &[Bounds<Pixels>]) -> Covers {
        let seen = hitbox.bounds.intersect(&hitbox.content_mask.bounds).intersect(&look.screen);
        if area(seen) <= 0. {
            return Vec::new();
        }
        let below = |at: &Point<Pixels>| !name.starts_with(FLOATING) && opened.iter().any(|opened| opened.contains(at) && !inside(seen, *opened));
        self.act(|window, _| {
            let on_top = |at: Point<Pixels>| look.controls.iter().filter(move |(_, other)| other.bounds.contains(&at) && other.content_mask.bounds.contains(&at));
            let mut points = Vec::new();
            for row in [0.15, 0.5, 0.85] {
                for column in [0.1, 0.3, 0.5, 0.7, 0.9] {
                    let at = point(seen.left() + seen.size.width * column, seen.top() + seen.size.height * row);
                    if below(&at) || hitbox.is_hovered_at(at, window) {
                        points.push(None);
                        continue;
                    }
                    let above: Vec<_> = on_top(at).filter(|(other, above)| *other != name && above.is_hovered_at(at, window)).collect();
                    if above.iter().any(|(other, _)| V::own_part(name, other)) {
                        points.push(None);
                        continue;
                    }
                    // The cover itself rather than what it holds.
                    let cover = above.iter().max_by(|(_, a), (_, b)| area(a.bounds).total_cmp(&area(b.bounds)));
                    points.push(Some(cover.map(|(name, _)| (*name).clone())));
                }
            }
            points
        })
    }

    fn problems_of_words(&mut self, checked: &Look, look: &Look, scrolls: &Scrolls, problems: &mut Vec<Problem>) {
        for words in &checked.words {
            let Some(loss) = words.loss else { continue };
            // What opened over the rest comes first.
            let owner = checked.owner(words).or_else(|| look.owner(words)).map(|(name, _)| name.as_str());
            let place = owner.or_else(|| look.part(words.bounds.intersect(&words.clip).center())).unwrap_or("the window");
            // A menu is named after its label, which may end with "…".
            if loss == Loss::Shortened && place.ends_with(&words.seen) {
                continue;
            }
            let whole = words.whole.as_deref();
            let letters = |text: &str| text.chars().filter(|c| !c.is_whitespace() && *c != '…').count();
            let own = self.root.update(&mut self.cx, |view, _| view.own_text(place, whole.unwrap_or(&words.seen)));
            if own && letters(&words.seen) > 0 {
                continue;
            }
            let sides: Vec<Side> = [Side::Left, Side::Right].into_iter().zip(words.past).filter(|(side, past)| *past > 0. && !scrolls.shows(words, *side, *past)).map(|(side, _)| side).collect();
            if loss == Loss::Clipped && sides.is_empty() {
                continue;
            }
            let left = whole.map_or(0., |whole| letters(&words.seen) as f32 / letters(whole).max(1) as f32);
            let left_words = match whole {
                Some(whole) if whole != words.seen => format!("“{}” is left of “{whole}”", words.seen),
                _ => format!("“{}” is left", words.seen),
            };
            // The control is cut with its text: that is one problem.
            if let Some(name) = owner
                && let Some(cut) = problems.iter_mut().find(|problem| problem.control == name && matches!(problem.kind, Kind::Cut | Kind::TooLarge))
            {
                cut.serious |= left < 0.8;
                cut.detail += &format!("; {left_words}");
                continue;
            }
            // The name of the control is enough, and does not change with its width.
            let control = owner.map_or_else(|| format!("“{}” in {place}", whole.unwrap_or(&words.seen)), |name| format!("text of {name}"));
            let (kind, detail) = match loss {
                Loss::Shortened => (Kind::TextShortened, left_words),
                Loss::Clipped => (Kind::TextCut, format!("{left_words}; cut {} by {}", sides[0].words(), look.cutter(words.clip, sides[0]))),
            };
            problems.push(Problem { control, kind, serious: left < 0.5, detail, bounds: words.bounds });
        }
    }
}

fn problem_of(name: &str, hitbox: &Hitbox, covers: Covers, look: &Look, scrolls: &Scrolls) -> Option<Problem> {
    let whole = hitbox.bounds;
    let clip = hitbox.content_mask.bounds.intersect(&look.screen);
    let seen = whole.intersect(&clip);
    let problem = |kind, serious, detail: String| Some(Problem { control: name.to_owned(), kind, serious, detail, bounds: whole });
    if whole.size.width < px(2.) || whole.size.height < px(2.) {
        return problem(Kind::Squashed, true, "it has no size".into());
    }
    let floating = name.starts_with(FLOATING);
    let found = |side: Side| {
        let brought = |side| scrolls.strays.contains(&(name.to_owned(), side));
        if side.across() { brought(Side::Left) || brought(Side::Right) } else { brought(Side::Top) || brought(Side::Bottom) }
    };
    let lost: Vec<Side> = Side::ALL.into_iter().filter(|side| side.past(whole, clip) > SLACK && !found(*side) && !reached(scrolls, clip, *side, side.past(whole, clip))).collect();
    let by = |sides: &[Side]| {
        let cuts: Vec<String> = sides.iter().map(|side| format!("{} by {} px, by {}", side.words(), side.past(whole, clip).round(), look.cutter(clip, *side))).collect();
        cuts.join("; ")
    };
    if !lost.is_empty() {
        let room = look.screen.size;
        if floating && (whole.size.width > room.width + px(SLACK) || whole.size.height > room.height + px(SLACK)) {
            return problem(Kind::TooLarge, true, format!("{} × {} px; cut {}", f32::from(whole.size.width).round(), f32::from(whole.size.height).round(), by(&lost)));
        }
        // What is left once the wheel has done all it can.
        let left = |across: bool| {
            let length = f32::from(if across { whole.size.width } else { whole.size.height });
            (1. - lost.iter().filter(|side| side.across() == across).map(|side| side.past(whole, clip)).sum::<f32>() / length).max(0.)
        };
        let left = left(true) * left(false);
        if left <= 0. {
            let edge = lost.iter().all(|side| side.past(look.screen, clip).abs() < SLACK);
            return problem(if edge { Kind::OffScreen } else { Kind::Hidden }, true, by(&lost));
        }
        // Half of a button can still be clicked, but not always understood.
        return problem(Kind::Cut, floating || left < 0.6, format!("{}; {:.0} % is left", by(&lost), left * 100.));
    }
    if area(seen) <= 0. {
        return None;
    }
    if let Some(view) = look.native.filter(|view| area(view.intersect(&seen)) > area(seen) * 0.05) {
        let part = area(view.intersect(&seen)) / area(seen);
        return problem(Kind::BehindView, floating || part > 0.25, format!("{:.0} % of it", part * 100.));
    }
    let points = covers.len();
    let hidden: Vec<_> = covers.into_iter().flatten().collect();
    // A corner under a scroll bar, for example, takes nothing away.
    (hidden.len() * 5 > points).then(|| {
        let by = hidden.iter().flatten().next().cloned();
        let part = look.part(seen.center()).unwrap_or("the window");
        let by = by.unwrap_or_else(|| format!("something without a name in {part}"));
        let kind = Kind::Covered;
        Problem { control: name.to_owned(), kind, serious: hidden.len() * 2 > points, detail: format!("{} of {points} points, by {by}", hidden.len()), bounds: whole }
    })
}

/// On which side a control is, when nothing of its own box shows.
fn stray(whole: Bounds<Pixels>, clip: Bounds<Pixels>) -> Option<Side> {
    if clip.size.height <= px(0.) {
        Some(if whole.top() >= clip.top() - px(SLACK) { Side::Bottom } else { Side::Top })
    } else if clip.size.width <= px(0.) {
        Some(if whole.left() >= clip.left() - px(SLACK) { Side::Right } else { Side::Left })
    } else {
        None
    }
}

/// The point of the clip that is the closest to this one: the wheel turns there.
fn nearest(clip: Bounds<Pixels>, to: Point<Pixels>) -> Point<Pixels> {
    let within = |at: Pixels, from: Pixels, length: Pixels| {
        let margin = px(3.).min(length / 2.);
        at.max(from + margin).min(from + length - margin)
    };
    point(within(to.x, clip.origin.x, clip.size.width), within(to.y, clip.origin.y, clip.size.height))
}

fn reached(scrolls: &Scrolls, clip: Bounds<Pixels>, side: Side, past: f32) -> bool {
    scrolls.areas.get(&(numbers(clip), side)).is_some_and(|(_, gone)| past <= gone + SLACK)
}
