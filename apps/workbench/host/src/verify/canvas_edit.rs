//! The `canvas-edit` mode, in Godot's interface: in the 2D view, a click finds what
//! is drawn, a frame takes several nodes, and gestures move them all, along the
//! grid or the sides of the other nodes.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::Command;
use crate::transform::Component;
use crate::{Workbench, demo};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, WeakEntity, Window, point, px};

const STEPS: usize = 22;
const FREE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
const SHIFT: Modifiers = Modifiers { shift: true, ..FREE };
const COMMAND: Modifiers = Modifiers { platform: true, ..FREE };

impl Interface<'_> {
    /// Where a point of the scene is in the window, once the whole scene is framed.
    fn place(&mut self, x: f32, y: f32) -> Point<Pixels> {
        self.place_in((-5., -5., 380., 300.), x, y)
    }

    /// The same for a scene whose nodes hold these sides, with the zoom of `frame()`.
    pub(super) fn place_in(&mut self, (left, top, right, bottom): (f32, f32, f32, f32), x: f32, y: f32) -> Point<Pixels> {
        let scale = self.window.scale_factor();
        self.with(|this| {
            let size = this.view.size;
            let (width, height) = ((f32::from(size.width) * scale).round(), (f32::from(size.height) * scale).round());
            let zoom = (width * 0.8 / (right - left)).min(height * 0.8 / (bottom - top)).min(2.);
            this.view.center() + point(px((x - (left + right) / 2.) * zoom / scale), px((y - (top + bottom) / 2.) * zoom / scale))
        })
    }

    /// A drag in the window, with the keys held at its press, then during it.
    pub(super) fn mouse(&mut self, from: Point<Pixels>, to: Point<Pixels>, press: Modifiers, during: Modifiers) {
        let button = MouseButton::Left;
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: from, modifiers: press, click_count: 1, ..Default::default() }), self.cx);
        if from != to {
            self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(button), modifiers: during }), self.cx);
            if demo::recording() {
                self.draw();
                demo::frame(self.window, 900, Some(to));
            }
        }
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers: during, click_count: 1 }), self.cx);
    }

    /// The same between two points of the scene.
    fn sweep(&mut self, from: (f32, f32), to: (f32, f32), press: Modifiers, during: Modifiers) {
        let (from, to) = (self.place(from.0, from.1), self.place(to.0, to.1));
        self.mouse(from, to, press, during);
    }

    fn touch(&mut self, at: (f32, f32), keys: Modifiers) {
        self.sweep(at, at, keys, keys);
    }

    pub(super) fn chosen(&mut self) -> Vec<String> {
        self.with(|this| this.selected_paths.to_vec())
    }

    /// The scene has all these lines; then the gesture is taken back in one step.
    fn wrote(&mut self, lines: &[&str]) {
        if demo::recording() {
            self.draw();
            demo::frame(self.window, 700, None);
        }
        let text = self.with(|this| this.document.text().to_owned());
        for line in lines {
            assert!(text.contains(line), "{line} is not in\n{text}");
        }
        self.key("cmd-z");
    }

    fn choose_nodes(&mut self, paths: &[&str]) {
        self.with(|this| {
            for (index, path) in paths.iter().enumerate() {
                this.select(path, index > 0);
            }
        });
    }

    fn canvas_edit(&mut self, step: usize) -> bool {
        // Every gesture is taken back before the next one.
        if self.with(|this| this.document.dirty()) != matches!(step, 6 | 8 | 12 | 14 | 16 | 19 | 21) {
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
                demo::clip("canvas-edit");
                self.touch((320., 80.), FREE);
            }
            2 => {
                assert_eq!(self.chosen(), ["Triangle"]);
                self.touch((365., 125.), FREE);
            }
            3 => {
                assert_eq!(self.chosen(), ["Behind"], "the corner of the triangle's box is not the triangle");
                self.touch((85., 195.), FREE);
            }
            4 => {
                assert!(self.chosen().is_empty(), "beside the line, in its box: {:?}", self.chosen());
                println!("CANVAS EDIT PICK PASS a click finds what is drawn, not its box");
                self.sweep((60., 60.), (240., 150.), FREE, FREE);
            }
            5 => {
                assert_eq!(self.chosen(), ["Left", "Left/Badge", "Right"]);
                self.sweep((90., 90.), (120.4, 90.), FREE, FREE);
            }
            6 => {
                // Godot rounds to the pixel, and the child goes with its parent.
                self.wrote(&["position = Vector2(130, 100)", "position = Vector2(230, 103)", "position = Vector2(10, 10)"]);
                println!("CANVAS EDIT GROUP PASS a frame takes several nodes, that move in one step of the history");
            }
            7 => {
                self.key("shift-g");
                assert!(self.with(|this| this.layout.canvas_snapping().grid_visible()), "the grid shows while it snaps");
                self.sweep((90., 90.), (120., 90.), FREE, FREE);
            }
            8 => self.wrote(&["position = Vector2(132, 100)", "position = Vector2(232, 103)"]),
            9 => {
                self.press("canvas:SnapSettings");
                self.press("canvas-snap:StepX");
                crate::test_text("20", self.window, self.cx);
                self.key("enter");
                self.draw();
                self.with(|this| this.send("frame"));
                self.choose_nodes(&["Right"]);
            }
            10 => {
                // The panel took some height: the scene is framed again, whole.
                self.with(|this| this.select("", false));
            }
            11 => {
                self.with(|this| this.send("frame"));
                self.choose_nodes(&["Right"]);
                self.sweep((195., 100.), (208., 100.), FREE, FREE);
            }
            12 => {
                self.wrote(&["position = Vector2(220, 104)"]);
                println!("CANVAS EDIT GRID PASS ⇧G, then a step of the panel");
            }
            13 => {
                self.press("canvas:GridSnap");
                self.key("shift-s");
                assert!(self.with(|this| this.layout.canvas_snapping().smart && !this.layout.canvas_snapping().grid));
                self.sweep((195., 100.), (195., 114.), FREE, FREE);
            }
            14 => self.wrote(&["position = Vector2(200, 120)"]),
            15 => self.sweep((195., 100.), (195., 114.), FREE, COMMAND),
            16 => {
                self.wrote(&["position = Vector2(200, 117)"]);
                println!("CANVAS EDIT SMART PASS the side of another node, unless ⌘ is held");
            }
            17 => {
                self.choose_nodes(&["Left"]);
                self.touch((210., 110.), SHIFT);
            }
            18 => {
                assert_eq!(self.chosen(), ["Left", "Right"], "⇧ adds the clicked node");
                self.with(|this| this.set_component(Component::Rotation));
                let pivot = self.place(100., 100.);
                let (sin, cos) = 40_f32.to_radians().sin_cos();
                self.mouse(pivot - point(px(0.), px(30.)), pivot + point(px(60. * sin), px(-60. * cos)), FREE, FREE);
            }
            19 => {
                let text = self.with(|this| this.document.text().to_owned());
                assert_eq!(text.matches("rotation = 0.785398").count(), 2, "{text}");
                self.key("cmd-z");
            }
            20 => {
                self.press("canvas-snap:Scale");
                self.with(|this| this.set_component(Component::Scale));
                let pivot = self.place(100., 100.);
                self.mouse(pivot + point(px(30.), px(0.)), pivot + point(px(45.6), px(0.)), FREE, FREE);
            }
            21 => {
                let text = self.with(|this| this.document.text().to_owned());
                assert_eq!(text.matches("scale = Vector2(1.5, 1.5)").count(), 2, "{text}");
                self.key("cmd-z");
                println!("CANVAS EDIT STEPS PASS both nodes turn by 45° and grow by a half");
                self.command(Command::Tool(Component::Position));
                demo::clip_end();
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "CANVAS EDIT", STEPS, |test, step| test.canvas_edit(step));
}
