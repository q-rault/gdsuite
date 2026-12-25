//! The `handles` mode, in Godot's interface: the sides of a shape, the points of a path
//! and of a polygon, dragged in the 3D view then in the 2D one, with Godot's keys.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::Command;
use crate::handles::PointMode;
use crate::{Workbench, demo};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, WeakEntity, Window, point, px};

const STEPS: usize = 36;
const FREE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
/// ⌘ turns the magnet of the 3D view on: the sides stop on whole metres.
const SNAP: Modifiers = Modifiers { platform: true, ..FREE };
const SHIFT: Modifiers = Modifiers { shift: true, ..FREE };
const ALT: Modifiers = Modifiers { alt: true, ..FREE };

fn moved(from: Point<Pixels>, x: f32, y: f32) -> Point<Pixels> {
    from + point(px(x), px(y))
}

fn middle(a: Point<Pixels>, b: Point<Pixels>) -> Point<Pixels> {
    point((a.x + b.x) / 2., (a.y + b.y) / 2.)
}

impl Interface<'_> {
    /// Selects a node and learns where its handles are. Ready once both are known.
    fn aim(&mut self, path: &str, places: &str) -> bool {
        if !self.selected(&[path]) {
            self.select_nodes(&[path]);
            self.with(|this| this.test.places_asked = false);
            return false;
        }
        if !self.with(|this| std::mem::replace(&mut this.test.places_asked, true)) {
            self.ask_places_at(places);
        }
        self.with(|this| this.test.places.is_some())
    }

    fn handle(&mut self, index: usize) -> Point<Pixels> {
        self.with(|this| {
            let [x, y] = this.test.places.as_ref().unwrap().handles[index];
            this.view.origin + point(this.view.size.width * x, this.view.size.height * y)
        })
    }

    fn handle_count(&mut self) -> usize {
        self.with(|this| this.test.places.as_ref().unwrap().handles.len())
    }

    fn pointer(&mut self, from: Point<Pixels>, to: Point<Pixels>, button: MouseButton, modifiers: Modifiers) {
        self.show(Some(from));
        self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: from, pressed_button: None, modifiers }), self.cx);
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: from, modifiers, click_count: 1, ..Default::default() }), self.cx);
        if from != to {
            for position in [middle(from, to), to] {
                self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(button), modifiers }), self.cx);
            }
        }
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers, click_count: 1 }), self.cx);
        self.with(|this| this.test.places_asked = false);
    }

    fn pull(&mut self, from: Point<Pixels>, to: Point<Pixels>, modifiers: Modifiers) {
        self.pointer(from, to, MouseButton::Left, modifiers);
    }

    fn click_at(&mut self, at: Point<Pixels>) {
        self.pull(at, at, FREE);
    }

    /// The numbers of the first line after `section` that starts with `name`.
    fn numbers(&mut self, section: &str, name: &str) -> Vec<f64> {
        let text = self.with(|this| this.document.text().to_owned());
        let after = &text[text.find(section).unwrap_or_else(|| panic!("{section} is missing"))..];
        let line = after.lines().find(|line| line.starts_with(name)).unwrap_or_else(|| panic!("{name} is missing in\n{after}"));
        let values = line.split_once(" = ").or_else(|| line.split_once(": ")).unwrap().1;
        let values = values.split_once('(').map_or(values, |(_, values)| values);
        values.trim_end_matches(['}', ')', ',']).split(", ").filter(|part| !part.is_empty()).map(|part| part.parse().unwrap()).collect()
    }

    fn undone(&mut self) {
        self.show(None);
        self.key("cmd-z");
        self.with(|this| this.test.places_asked = false);
    }

    fn mode(&mut self, mode: &str, wanted: PointMode) {
        self.press(mode);
        assert!(self.with(|this| this.point_mode == wanted));
        self.with(|this| this.test.places_asked = false);
    }

    fn handles_3d(&mut self, step: usize) -> bool {
        match step {
            0 => {
                self.with(|this| {
                    this.layout.set_share(&[], 0.16);
                    this.layout.set_share(&[true], 0.84);
                });
                self.select_nodes(&["."]);
            }
            1 => {
                self.with(|this| this.send("frame"));
                self.select_nodes(&["Body/Box"]);
            }
            // The side of the box that looks at X, brought from -2 to -1.
            2 => {
                if !self.aim("Body/Box", "[[-1, 0, 0]]") {
                    return false;
                }
                assert_eq!(self.handle_count(), 6);
                demo::clip("handles-3d");
                let (from, to) = (self.handle(0), self.place_of(0));
                self.pull(from, to, SNAP);
            }
            3 => {
                assert_eq!(self.numbers("id=\"Box\"", "size"), [3., 2., 2.]);
                assert_eq!(self.numbers("name=\"Box\"", "transform")[9..], [-2.5, 0., 0.], "the other side stays in place");
                self.undone();
            }
            4 => {
                assert!(self.with(|this| !this.document.dirty()), "one step of the history takes the size and the place back");
                if !self.aim("Body/Box", "[[-1, 0, 0]]") {
                    return false;
                }
                let (from, to) = (self.handle(0), self.place_of(0));
                self.pull(from, to, Modifiers { alt: true, ..SNAP });
            }
            5 => {
                assert_eq!(self.numbers("id=\"Box\"", "size"), [4., 2., 2.]);
                assert_eq!(self.numbers("name=\"Box\"", "transform")[9..], [-3., 0., 0.], "⌥ moves both sides");
                println!("HANDLES BOX PASS a side of a shape moves, or both with ⌥, in one edit");
            }
            6 => {
                if !self.aim("Body/Pill", "[[0.8, 0, 0]]") {
                    return false;
                }
                assert_eq!(self.handle_count(), 3);
                let (from, to) = (self.handle(2), self.place_of(0));
                self.pull(from, to, FREE);
            }
            7 => {
                let radius = self.numbers("id=\"Pill\"", "radius")[0];
                assert!((radius - 0.8).abs() < 0.02, "{radius}");
                println!("HANDLES ROUND PASS a shape takes its radius from the pointer");
            }
            8 => {
                if !self.aim("Rail", "[[2, 1.5, 0]]") {
                    return false;
                }
                self.mode("points:add", PointMode::Add);
            }
            9 => {
                if !self.aim("Rail", "[[2, 1.5, 0]]") {
                    return false;
                }
                let at = self.place_of(0);
                self.click_at(at);
            }
            10 => {
                assert_eq!(self.numbers("id=\"Rail\"", "point_count"), [3.]);
                self.mode("points:edit", PointMode::Edit);
            }
            // A click on the curve cuts it, and ⇧ pulls the handles out of a point.
            11 => {
                if !self.aim("Rail", "[[3, 0, 0]]") {
                    return false;
                }
                let at = middle(self.handle(0), self.handle(1));
                self.click_at(at);
            }
            12 => {
                assert_eq!(self.numbers("id=\"Rail\"", "point_count"), [4.]);
                if !self.aim("Rail", "[[3, 0, 0]]") {
                    return false;
                }
                let from = self.handle(1);
                self.pull(from, moved(from, 30., 20.), SHIFT);
            }
            13 => {
                if !self.aim("Rail", "[]") {
                    return false;
                }
                assert_eq!(self.handle_count(), 6, "four points and the two handles of the second");
                let points = self.numbers("id=\"Rail\"", "\"points\"");
                assert_eq!(points[9..12].iter().map(|value| -value).collect::<Vec<_>>(), points[12..15], "the two handles stay in line");
                let from = self.handle(5);
                self.pull(from, moved(from, 0., -40.), ALT);
            }
            14 => {
                let points = self.numbers("id=\"Rail\"", "\"points\"");
                assert_ne!(points[9..12].iter().map(|value| -value).collect::<Vec<_>>(), points[12..15], "⌥ parts them");
                self.press("points:close");
                self.with(|this| this.test.places_asked = false);
            }
            15 => {
                self.holds("closed = true");
                println!("HANDLES PATH PASS points added, inserted and bent, then the curve is closed");
            }
            16 => {
                if !self.aim("Body/Wall", "[]") {
                    return false;
                }
                let at = self.handle(2);
                self.pointer(at, at, MouseButton::Right, FREE);
            }
            _ => {
                assert_eq!(self.numbers("name=\"Wall\"", "polygon").len(), 6, "a right click removes a point");
                self.show(None);
                demo::clip_end();
                println!("HANDLES WALL PASS a right click removes a point of a polygon");
                self.command(Command::Save);
            }
        }
        true
    }

    fn handles_2d(&mut self, step: usize) -> bool {
        match step {
            0 => {
                assert!(self.with(|this| !this.document.dirty()), "the 3D scene is saved");
                self.with(|this| this.open_tab(std::path::Path::new("handles/flat.tscn")).unwrap());
            }
            1 => self.select_nodes(&["."]),
            2 => {
                self.with(|this| this.send("frame"));
                self.select_nodes(&["Body/Box"]);
            }
            3 => {
                if !self.aim("Body/Box", "[]") {
                    return false;
                }
                assert_eq!(self.handle_count(), 8);
                assert_eq!(self.with(|this| this.test.places.as_ref().unwrap().daylight), [false; 2], "no sun nor sky behind a 2D scene");
                demo::clip("handles-2d");
                let from = self.handle(0);
                self.pull(from, moved(from, 40., 0.), FREE);
            }
            4 => {
                let (size, place) = (self.numbers("id=\"Box\"", "size"), self.numbers("name=\"Box\"", "position"));
                assert!(size[0] > 90. && size[1] == 60., "{size:?}");
                assert!((place[0] - 60. - (size[0] - 80.) / 2.).abs() < 0.01 && place[1] == 100., "{place:?}");
                self.undone();
            }
            5 => {
                assert!(self.with(|this| !this.document.dirty()));
                if !self.aim("Body/Box", "[]") {
                    return false;
                }
                let from = self.handle(1);
                self.pull(from, moved(from, 30., 30.), FREE);
            }
            6 => println!("HANDLES RECT PASS a corner of a 2D shape moves, the other one stays"),
            7 => {
                if !self.aim("Body/Ray", "[]") {
                    return false;
                }
                let from = self.handle(0);
                self.pull(from, moved(from, 50., -20.), FREE);
            }
            8 => {
                let target = self.numbers("name=\"Ray\"", "target_position");
                assert!(target[0] > 10. && target[1] < 50., "{target:?}");
            }
            // The side of a polygon under the pointer opens, and the new point follows.
            9 => {
                if !self.aim("Body/Hull", "[]") {
                    return false;
                }
                let from = middle(self.handle(0), self.handle(1));
                self.pull(from, moved(from, 0., -40.), FREE);
            }
            10 => {
                let points = self.numbers("name=\"Hull\"", "polygon");
                assert_eq!(points.len(), 10);
                assert!(points[3] < 0., "the new point is above the side: {points:?}");
                self.mode("points:remove", PointMode::Remove);
            }
            11 => {
                if !self.aim("Body/Hull", "[]") {
                    return false;
                }
                let at = self.handle(3);
                self.click_at(at);
            }
            12 => {
                assert_eq!(self.numbers("name=\"Hull\"", "polygon").len(), 8);
                println!("HANDLES POLYGON PASS a side opened and a point removed");
            }
            // A first click makes the resource the points go in.
            13 => {
                if !self.aim("Shade", "[]") {
                    return false;
                }
                assert!(self.with(|this| this.point_mode == PointMode::Edit), "another node starts with the points it has");
                self.mode("points:add", PointMode::Add);
                let at = self.with(|this| this.view.center());
                self.click_at(at);
            }
            14 => {
                self.holds("OccluderPolygon2D");
                let at = self.with(|this| this.view.center());
                self.click_at(at);
            }
            15 => {
                let at = self.with(|this| this.view.center());
                self.click_at(moved(at, 60., 0.));
            }
            16 => {
                let text = self.with(|this| this.document.text().to_owned());
                let polygon = text.split("\n\n").find(|section| section.contains("type=\"OccluderPolygon2D\"")).unwrap();
                assert!(!polygon.contains("polygon ="), "two points wait for the third: {polygon}");
                let at = self.with(|this| this.view.center());
                self.click_at(moved(at, 60., 50.));
            }
            _ => {
                assert_eq!(self.numbers("type=\"OccluderPolygon2D\"", "polygon").len(), 6);
                self.show(None);
                demo::clip_end();
                println!("HANDLES CREATE PASS an empty occluder gets its polygon, point by point");
                self.command(Command::Save);
            }
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "HANDLES", STEPS, |test, step| if step < 18 { test.handles_3d(step) } else { test.handles_2d(step - 18) });
}
