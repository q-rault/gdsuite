//! The `placing` mode, in Godot's interface: Page Down puts the selection on the
//! floor, B held brings a vertex onto another one, and the paths show their curve
//! and their points.

use super::interface::Interface;
use super::shader_editor::run;
use crate::{Workbench, demo};
use gpui::{
    App, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    WeakEntity, Window, point, px,
};

const STEPS: usize = 33;
const FREE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
/// A top corner of the slab, one of the block, one of the crate, and the marker.
const PLACES: &str = "[[0.5, 1.5, -0.5], [1.5, 1, 0.5], [-1.5, 2.5, 0.5], [0, 1, 2]]";
const SLAB: usize = 0;
const BLOCK: usize = 1;
const CRATE: usize = 2;

/// What the preview says of the places it was asked about and of its marks.
#[derive(serde::Deserialize)]
pub(crate) struct Places {
    places: Vec<[f32; 2]>,
    marks: [bool; 2],
    path: [u32; 2],
    pub(super) handles: Vec<[f32; 2]>,
    pub(super) daylight: [bool; 2],
}

impl Interface<'_> {
    fn ask_places(&mut self) {
        self.ask_places_at(PLACES);
    }

    /// Asks where some places of the world are in the view.
    pub(super) fn ask_places_at(&mut self, places: &str) {
        self.with(|this| {
            this.test.places = None;
            this.send(&format!("places_probe {places}"));
        });
    }

    pub(super) fn place_of(&mut self, index: usize) -> Point<Pixels> {
        self.with(|this| {
            let [x, y] = this.test.places.as_ref().unwrap().places[index];
            this.view.origin + point(this.view.size.width * x, this.view.size.height * y)
        })
    }

    fn marks(&mut self) -> [bool; 2] {
        self.with(|this| this.test.places.as_ref().unwrap().marks)
    }

    fn hover(&mut self, position: Point<Pixels>, pressed_button: Option<MouseButton>) {
        self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, modifiers: FREE }), self.cx);
    }

    fn button(&mut self, position: Point<Pixels>, button: MouseButton) {
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers: FREE, click_count: 1, ..Default::default() }), self.cx);
    }

    fn let_go(&mut self, position: Point<Pixels>) {
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, modifiers: FREE, click_count: 1 }), self.cx);
    }

    fn hold_b(&mut self) {
        let keystroke = Keystroke::parse("b").unwrap();
        self.window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }), self.cx);
        assert!(self.with(|this| this.vertex_snap.is_some()), "B is held over the view");
    }

    fn release_b(&mut self) {
        self.window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: Keystroke::parse("b").unwrap() }), self.cx);
        assert!(self.with(|this| this.vertex_snap.is_none()));
    }

    pub(super) fn select_nodes(&mut self, paths: &[&str]) {
        self.with(|this| {
            for (index, path) in paths.iter().enumerate() {
                this.select(path, index > 0);
            }
        });
        let focus = self.with(|this| this.focus.clone());
        self.window.focus(&focus, self.cx);
    }

    pub(super) fn selected(&mut self, paths: &[&str]) -> bool {
        self.with(|this| this.selected_paths.iter().eq(paths))
    }

    fn stands(&mut self, places: &[&str]) {
        let text = self.with(|this| this.document.text().to_owned());
        for place in places {
            assert!(text.contains(&format!("transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, {place})")), "{place} is not in\n{text}");
        }
    }

    pub(super) fn show(&mut self, at: Option<Point<Pixels>>) {
        if demo::recording() {
            self.draw();
            demo::frame(self.window, 1100, at);
        }
    }

    fn placing(&mut self, step: usize) -> bool {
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
                self.select_nodes(&["Crate"]);
            }
            2 => {
                if !self.selected(&["Crate"]) {
                    return false;
                }
                demo::clip("placing");
                self.show(None);
                self.key("pagedown");
            }
            3 => {
                self.stands(&["-2, 0.5, 0"]);
                self.show(None);
                self.key("cmd-z");
            }
            4 => self.select_nodes(&["Crate", "Slab"]),
            5 => {
                if !self.selected(&["Crate", "Slab"]) {
                    return false;
                }
                assert!(self.with(|this| !this.document.dirty()));
                self.key("pagedown");
            }
            6 => {
                self.stands(&["-2, 0.5, 0", "0, 0.5, -1"]);
                self.show(None);
                self.key("cmd-z");
            }
            7 => {
                assert!(self.with(|this| !this.document.dirty()), "one step of the history takes both back");
                self.select_nodes(&["Far"]);
            }
            8 => {
                if !self.selected(&["Far"]) {
                    return false;
                }
                self.key("pagedown");
            }
            9 => {
                self.with(|this| {
                    assert!(!this.document.dirty());
                    assert_eq!(this.status, "Aucun sol solide sous la sélection.");
                });
                println!("PLACING FLOOR PASS the selection goes down to what is solid, in one step");
                self.select_nodes(&["Slab"]);
            }
            10 => {
                if !self.selected(&["Slab"]) {
                    return false;
                }
                self.ask_places();
            }
            11 => {
                if self.with(|this| this.test.places.is_none()) {
                    return false;
                }
                let from = self.place_of(SLAB);
                self.hover(from + point(px(3.), px(2.)), None);
                self.hold_b();
                self.ask_places();
            }
            12 | 14 | 20 | 22 => {
                if self.with(|this| this.test.places.is_none()) {
                    return false;
                }
                match step {
                    12 => {
                        assert_eq!(self.marks(), [true, false], "the closest vertex of the selection is marked");
                        let (from, to) = (self.place_of(SLAB), self.place_of(BLOCK));
                        self.show(Some(from));
                        self.button(from + point(px(3.), px(2.)), MouseButton::Left);
                        self.hover(to + point(px(-4.), px(3.)), Some(MouseButton::Left));
                        self.ask_places();
                    }
                    14 => {
                        assert_eq!(self.marks(), [true, true]);
                        let to = self.place_of(BLOCK) + point(px(-4.), px(3.));
                        self.show(Some(to));
                        self.let_go(to);
                        self.release_b();
                    }
                    20 => {
                        // The block has no collision shape.
                        assert_eq!(self.marks(), [true, false], "with ⇧ only the shapes count");
                        let at = self.place_of(BLOCK);
                        self.window.dispatch_event(PlatformInput::ModifiersChanged(ModifiersChangedEvent { modifiers: FREE, capslock: Default::default() }), self.cx);
                        self.hover(at, Some(MouseButton::Left));
                        self.ask_places();
                    }
                    _ => {
                        assert_eq!(self.marks(), [true, true], "and the meshes again without it");
                        let at = self.place_of(BLOCK);
                        self.button(at, MouseButton::Right);
                        self.let_go(at);
                        self.release_b();
                    }
                }
            }
            13 | 21 => {}
            15 => {
                self.stands(&["1, 1.5, 0"]);
                self.show(None);
                self.key("cmd-z");
                println!("PLACING VERTEX PASS a vertex of the selection goes onto a vertex of another node");
            }
            16 => self.select_nodes(&["Crate"]),
            17 => {
                if !self.selected(&["Crate"]) {
                    return false;
                }
                let from = self.place_of(CRATE);
                self.hover(from, None);
                self.hold_b();
            }
            18 => {
                let shift = Modifiers { shift: true, ..FREE };
                self.window.dispatch_event(PlatformInput::ModifiersChanged(ModifiersChangedEvent { modifiers: shift, capslock: Default::default() }), self.cx);
                let (from, to) = (self.place_of(CRATE), self.place_of(BLOCK));
                self.button(from, MouseButton::Left);
                self.hover(to, Some(MouseButton::Left));
            }
            19 => self.ask_places(),
            23 => {
                self.with(|this| assert!(!this.document.dirty(), "a right click puts the crate back"));
                println!("PLACING KEYS PASS ⇧ goes to the collision shapes and a right click cancels");
                self.select_nodes(&["Spot"]);
            }
            24 => {
                if !self.selected(&["Spot"]) {
                    return false;
                }
                let at = self.place_of(BLOCK);
                self.hover(at, None);
                self.hold_b();
                self.button(at, MouseButton::Left);
                self.let_go(at);
                self.release_b();
            }
            25 => {
                self.stands(&["1.5, 1, 0.5"]);
                self.show(None);
                self.key("cmd-z");
                println!("PLACING ORIGIN PASS a node without a vertex goes with its origin");
            }
            26 => self.select_nodes(&["Rail"]),
            27 => {
                if !self.selected(&["Rail"]) {
                    return false;
                }
                self.show(None);
                self.ask_places();
            }
            28 => {
                if self.with(|this| this.test.places.is_none()) {
                    return false;
                }
                assert_eq!(self.with(|this| this.test.places.as_ref().unwrap().path), [3, 4], "the points of the path and their handles");
                self.show(None);
                assert!(self.with(|this| !this.document.dirty()));
                self.with(|this| this.open_tab(std::path::Path::new("placing/map.tscn")).unwrap());
            }
            29 => self.ask_places(),
            30 => {
                if self.with(|this| this.test.places.is_none()) {
                    return false;
                }
                assert_eq!(self.with(|this| this.test.places.as_ref().unwrap().path), [0, 0], "the points of the other scene are gone");
                self.select_nodes(&["Road"]);
            }
            31 => {
                if !self.selected(&["Road"]) {
                    return false;
                }
                self.with(|this| this.send("frame"));
                self.ask_places();
            }
            _ => {
                if self.with(|this| this.test.places.is_none()) {
                    return false;
                }
                assert_eq!(self.with(|this| this.test.places.as_ref().unwrap().path), [3, 2], "in 2D, a corner has no handle");
                self.show(None);
                println!("PLACING PATH PASS the selected path shows its points and its handles");
            }
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "PLACING", STEPS, |test, step| test.placing(step));
}
