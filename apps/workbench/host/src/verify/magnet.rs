//! The `magnet` mode, in Godot's interface: the snapping switch with its key
//! and its button, the keys held during a drag, the steps typed under the
//! header, and a gesture of the pointer that Enter confirms.

use crate::commands::Command;
use crate::{TestInput, Workbench, demo, run_test_input, test_key, test_text};
use gpui::{App, Modifiers, MouseButton, Pixels, PlatformInput, Point, WeakEntity, Window, point};
use std::time::{Duration, Instant};

const STEPS: usize = 12;
/// How far the drags go: no multiple of a step used here.
const DISTANCE: f64 = 2.3;

struct Magnet<'a> {
    entity: &'a WeakEntity<Workbench>,
    window: &'a mut Window,
    cx: &'a mut App,
    /// Where the node starts, and the units that one pixel of the drag moves it.
    from: f64,
    per_pixel: f64,
}

impl Magnet<'_> {
    fn with<R>(&mut self, read: impl FnOnce(&mut Workbench) -> R) -> R {
        self.entity.update(self.cx, |this, _| read(this)).unwrap()
    }

    fn press(&mut self, name: &str) {
        self.with(|this| this.test.points.clear());
        self.window.draw(self.cx).clear(self.cx);
        let at = self.with(|this| *this.test.points.get(name).or_else(|| this.properties.verify_points.get(name)).unwrap_or_else(|| panic!("{name} was not drawn")));
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn picture(&mut self, at: Point<Pixels>) {
        if demo::recording() {
            self.window.draw(self.cx).clear(self.cx);
            demo::frame(self.window, 900, Some(at));
        }
    }

    fn pointer(&mut self, position: Point<Pixels>, modifiers: Modifiers, pressed: bool) {
        self.window.dispatch_event(
            PlatformInput::MouseMove(gpui::MouseMoveEvent { position, pressed_button: pressed.then_some(MouseButton::Left), modifiers }),
            self.cx,
        );
    }

    /// Drags the X handle over `length` pixels with keys held.
    fn drag(&mut self, length: f64, modifiers: Modifiers) {
        let (start, along) = self.with(|this| this.test.handle.expect("Godot gave the handle"));
        let axis = along - start;
        let size = f64::from(f32::from(axis.x)).hypot(f64::from(f32::from(axis.y)));
        let end = start + point(axis.x * (length / size) as f32, axis.y * (length / size) as f32);
        assert!(self.with(|this| this.view.contains(&end)), "the drag stays in the view");
        self.window.dispatch_event(
            PlatformInput::MouseDown(gpui::MouseDownEvent { button: MouseButton::Left, position: start, modifiers, click_count: 1, ..Default::default() }),
            self.cx,
        );
        self.pointer(end, modifiers, true);
        self.window.dispatch_event(PlatformInput::MouseUp(gpui::MouseUpEvent { button: MouseButton::Left, position: end, modifiers, click_count: 1 }), self.cx);
        self.picture(end);
    }

    fn drag_far(&mut self, modifiers: Modifiers) {
        self.drag(DISTANCE / self.per_pixel, modifiers);
    }

    /// How far the last gesture moved the node along X, then back.
    fn moved(&mut self) -> f64 {
        let from = self.from;
        let moved = self.with(|this| this.pose.unwrap().position[0]) - from;
        self.picture(self.window.mouse_position());
        test_key("cmd-z", self.window, self.cx);
        (moved * 1000.).round() / 1000.
    }

    fn step(&mut self, step: usize) {
        let command = Modifiers { platform: true, ..Modifiers::default() };
        let shift = Modifiers { shift: true, ..Modifiers::default() };
        match step {
            0 => {
                assert!(!self.with(|this| this.layout.snapping().on));
                self.with(|this| this.send("gizmo_probe 0"));
            }
            1 => {
                self.from = self.with(|this| this.pose.unwrap().position[0]);
                self.drag(40., shift);
            }
            2 => {
                let moved = self.moved();
                assert!(moved.abs() > 0.01 && (moved / 0.05).fract().abs() > 0.01, "{moved} is free");
                self.per_pixel = moved.abs() / 40.;
                println!("MAGNET FREE PASS {moved} units with the switch off, ⇧ alone does not snap in Godot's interface");
            }
            3 => {
                demo::clip("snap-keys");
                test_key("y", self.window, self.cx);
                assert!(self.with(|this| this.layout.snapping().on), "Y turns it on");
                self.drag_far(Modifiers::default());
            }
            4 => {
                assert_eq!(self.moved().abs(), 2.);
                println!("MAGNET SWITCH PASS Y, then steps of one unit");
            }
            5 => self.drag_far(command),
            6 => {
                let moved = self.moved().abs();
                assert!((moved - DISTANCE).abs() < 0.1 && moved != 2., "{moved}");
                println!("MAGNET HELD PASS ⌘ held lets it move freely: {moved}");
            }
            7 => self.drag_far(shift),
            8 => {
                assert_eq!(self.moved().abs(), DISTANCE);
                println!("MAGNET FINER PASS ⇧ divides the step by ten");
                self.press("header:Viewport:Transformation");
                self.press("header-entry:Régler le magnétisme…");
                self.press("snap:position");
                test_text("0", self.window, self.cx);
                test_key("enter", self.window, self.cx);
                assert!(self.with(|this| this.number_input.is_some() && this.status.contains("plus grand que zéro")));
                test_key("cmd-a", self.window, self.cx);
                test_text("3/2", self.window, self.cx);
                test_key("enter", self.window, self.cx);
                assert!(self.with(|this| this.number_input.is_none()), "the field takes a calculation");
            }
            9 => {
                // The steps took some height: the handle is elsewhere in the view.
                self.with(|this| {
                    this.test.handle = None;
                    this.send("gizmo_probe 0");
                });
            }
            10 => self.drag_far(Modifiers::default()),
            11 => {
                assert_eq!(self.moved().abs(), 3.);
                demo::clip_end();
                println!("MAGNET STEPS PASS a step of 1.5 units");
            }
            _ => unreachable!(),
        }
    }

    /// Godot's gesture without a handle, confirmed by Enter where the pointer is.
    fn by_pointer(&mut self) {
        let center = self.with(|this| this.view.center());
        self.pointer(center, Modifiers::default(), false);
        self.press("header:Viewport:Transformation");
        let label = format!("header-entry:{}", Command::Modal(crate::transform::Component::Position).label());
        self.press(&label);
        assert!(self.with(|this| this.modal_active()));
        let center = self.with(|this| this.view.center());
        self.pointer(center + point(gpui::px(90.), gpui::px(35.)), Modifiers::default(), false);
        // The axis comes after the pointer: the step still counts.
        test_key("x", self.window, self.cx);
        test_key("enter", self.window, self.cx);
    }

    fn end(&mut self) {
        let moved = self.moved().abs();
        assert!(moved >= 1.5 && moved % 1.5 == 0., "{moved}");
        println!("MAGNET POINTER PASS Enter keeps the step: {moved}");
        test_key("escape", self.window, self.cx);
        assert!(!self.with(|this| this.snapping_shown), "Escape closes the steps");
        self.press("snap:switch");
        assert!(!self.with(|this| this.layout.snapping().on));
        println!("MAGNET OFF PASS the button turns it off");
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let (mut from, mut per_pixel) = (0., 0.);
            for step in 0..STEPS + 3 {
                loop {
                    cx.background_executor().timer(Duration::from_millis(if demo::enabled() { 300 } else { 60 })).await;
                    let ready = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "magnet step {step}: {}", this.status);
                            !this.busy() && !this.revival.active() && (step == 0 || this.test.handle.is_some())
                        })
                        .unwrap();
                    if ready {
                        break;
                    }
                }
                cx.update(|window, cx| {
                    let mut magnet = Magnet { entity: &entity, window, cx, from, per_pixel };
                    match step {
                        STEPS => magnet.by_pointer(),
                        step if step == STEPS + 1 => magnet.end(),
                        step if step == STEPS + 2 => assert!(!magnet.with(|this| this.any_dirty()), "every gesture was undone"),
                        step => magnet.step(step),
                    }
                    (from, per_pixel) = (magnet.from, magnet.per_pixel);
                    window.refresh();
                })
                .unwrap();
            }
            println!("MAGNET PASS");
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
