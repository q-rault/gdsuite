//! The `resize` mode, in Godot's interface: the handles around a sprite, a
//! turned one and a Control, then the region of a sprite. Godot then writes the
//! scene again, line for line.

use super::interface::Interface;
use super::shader_editor::run;
use crate::{Workbench, demo};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, WeakEntity, Window};

const STEPS: usize = 19;
/// The floor, and the mark of the root.
const SCENE: (f32, f32, f32, f32) = (-5., -5., 400., 300.);
const FREE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
const SHIFT: Modifiers = Modifiers { shift: true, ..FREE };
const ALT: Modifiers = Modifiers { alt: true, ..FREE };

impl Interface<'_> {
    /// Drags a handle from one point of the scene to another.
    fn pull_side(&mut self, from: (f32, f32), to: (f32, f32), keys: Modifiers) {
        let (from, to) = (self.place_in(SCENE, from.0, from.1), self.place_in(SCENE, to.0, to.1));
        self.mouse(from, to, keys, keys);
    }

    /// The section of a node has these lines, and not those.
    #[track_caller]
    fn node_has(&mut self, node: &str, lines: &[&str]) {
        if demo::recording() {
            self.draw();
            demo::frame(self.window, 700, None);
        }
        let (text, status) = self.with(|this| (this.document.text().to_owned(), this.status.clone()));
        let section = text.split_once(&format!("[node name=\"{node}\"")).unwrap().1.split("\n[").next().unwrap().to_owned();
        for line in lines {
            assert!(section.contains(&format!("\n{line}\n")) || section.ends_with(&format!("\n{line}")), "{line} is not in {section}: {status}");
        }
    }

    /// Whether this node is selected. Asks for it otherwise: an undo may hold the first request.
    fn takes(&mut self, node: &str) -> bool {
        let taken = self.chosen() == [node];
        if !taken {
            self.with(|this| this.select(node, false));
        }
        taken
    }

    fn resize(&mut self, step: usize) -> bool {
        // Every gesture but the last ones is taken back before the next one.
        if step < 16 && self.with(|this| this.document.dirty()) != matches!(step, 3 | 5 | 7 | 10 | 12 | 15) {
            return false;
        }
        match step {
            0 => {
                self.with(|this| {
                    this.layout.set_share(&[], 0.2);
                    this.layout.set_share(&[true], 0.8);
                    this.select("", false);
                });
                self.draw();
            }
            1 => {
                self.with(|this| this.send("frame"));
                _ = self.takes("Hero");
            }
            2 => {
                if !self.takes("Hero") {
                    return false;
                }
                demo::clip("resize-2d");
                self.pull_side((132., 100.), (164., 100.), FREE);
            }
            3 => {
                self.node_has("Hero", &["position = Vector2(116, 100)", "scale = Vector2(3, 2)"]);
                self.key("cmd-z");
            }
            4 => self.pull_side((132., 132.), (164., 150.), SHIFT),
            5 => {
                self.node_has("Hero", &["position = Vector2(116, 116)", "scale = Vector2(3, 3)"]);
                self.key("cmd-z");
            }
            6 => self.pull_side((132., 100.), (164., 100.), ALT),
            7 => {
                self.node_has("Hero", &["position = Vector2(100, 100)", "scale = Vector2(4, 2)"]);
                println!("RESIZE SPRITE PASS by a side, by a corner with ⇧, and from its middle with ⌥");
                self.key("cmd-z");
            }
            8 => _ = self.takes("Turned"),
            9 => {
                if !self.takes("Turned") {
                    return false;
                }
                // A quarter turn: its top is on the right.
                self.pull_side((316., 100.), (332., 100.), FREE);
            }
            10 => {
                self.node_has("Turned", &["position = Vector2(308, 100)", "scale = Vector2(1, 1.5)"]);
                println!("RESIZE TURNED PASS along its own axes");
                self.key("cmd-z");
            }
            11 => {
                if !self.takes("Panel") {
                    return false;
                }
                self.pull_side((60., 220.), (40., 220.), FREE);
            }
            12 => {
                self.node_has("Panel", &["offset_left = 40.0", "offset_right = 140.0"]);
                println!("RESIZE CONTROL PASS the offsets of the pulled side only");
                self.key("cmd-z");
            }
            13 => {
                if !self.takes("Strip") || self.with(|this| this.find_property("region_enabled").is_none()) {
                    return false;
                }
                self.press("canvas:region");
                // Escape drops a drag.
                let (from, to) = (self.place_in(SCENE, 316., 220.), self.place_in(SCENE, 340., 220.));
                let (button, modifiers) = (MouseButton::Left, FREE);
                self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: from, modifiers, click_count: 1, ..Default::default() }), self.cx);
                self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(button), modifiers }), self.cx);
                self.key("escape");
                self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers, click_count: 1 }), self.cx);
            }
            14 => self.pull_side((316., 220.), (332., 220.), FREE),
            15 => {
                self.node_has("Strip", &["position = Vector2(308, 220)", "region_rect = Rect2(0, 0, 32, 32)"]);
                self.key("cmd-z");
            }
            16 => self.pull_side((284., 220.), (268., 220.), FREE),
            17 => {
                if !self.with(|this| this.document.dirty()) {
                    return false;
                }
                self.node_has("Strip", &["position = Vector2(292, 220)", "region_rect = Rect2(0, 0, 32, 32)"]);
                println!("RESIZE REGION PASS more of the image, with the other side still");
                self.press("canvas:region");
                self.pull_side((292., 236.), (292., 252.), FREE);
            }
            18 => {
                self.node_has("Strip", &["position = Vector2(292, 228)", "scale = Vector2(1, 1.5)", "region_rect = Rect2(0, 0, 32, 32)"]);
                demo::clip_end();
                assert!(self.with(|this| this.save()));
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "RESIZE", STEPS, |test, step| test.resize(step));
}
