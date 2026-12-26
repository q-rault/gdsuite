//! The `perspective` mode: the menu of the active view turns it to the six
//! sides of the world and changes its projection. What Godot's cameras do is
//! read back after each choice.

use crate::commands::Command;
use crate::views::{ViewAxis, ViewRow};
use crate::{TestInput, Workbench, demo, run_test_input, test_key};
use gpui::{App, WeakEntity, Window};
use std::time::{Duration, Instant};

const STEPS: usize = 14;

/// Each side, and where its camera looks.
const SIDES: [(ViewAxis, [f64; 3]); 6] = [
    (ViewAxis::Top, [0., -1., 0.]),
    (ViewAxis::Bottom, [0., 1., 0.]),
    (ViewAxis::Left, [1., 0., 0.]),
    (ViewAxis::Right, [-1., 0., 0.]),
    (ViewAxis::Front, [0., 0., -1.]),
    (ViewAxis::Rear, [0., 0., 1.]),
];

struct Perspective<'a> {
    entity: &'a WeakEntity<Workbench>,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Perspective<'_> {
    fn with<R>(&mut self, read: impl FnOnce(&mut Workbench) -> R) -> R {
        self.entity.update(self.cx, |this, _| read(this)).unwrap()
    }

    fn press(&mut self, name: &str) {
        self.with(|this| this.test.points.clear());
        self.window.draw(self.cx).clear(self.cx);
        let at = self.with(|this| *this.test.points.get(name).unwrap_or_else(|| panic!("{name} was not drawn")));
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn choose(&mut self, axis: ViewAxis) {
        self.press("header:Viewport:Perspective");
        self.press(&format!("header-entry:{}", axis.label()));
    }

    fn picture(&mut self) {
        if demo::recording() {
            self.window.draw(self.cx).clear(self.cx);
            demo::frame(self.window, 900, None);
        }
    }

    /// `seen` is the active view, as Godot reported it after the last step.
    fn step(&mut self, step: usize, seen: Option<&ViewRow>) {
        let near = |a: [f64; 3], b: [f64; 3], by: f64| a.iter().zip(b).all(|(a, b)| (a - b).abs() < by);
        if let (1..=6, Some(view)) = (step, seen) {
            let (axis, look) = SIDES[step - 1];
            assert!(view.orthogonal && near(view.look, look, 0.001), "{axis:?}: {view:?}");
            assert_eq!(self.with(|this| this.view_axis()), axis);
            assert!(self.with(|this| this.menu_state.as_ref().unwrap().checks(Command::View(axis))), "the menu marks it");
            self.picture();
        }
        match step {
            0 => {
                demo::clip("view-menu");
                self.choose(SIDES[0].0);
            }
            1..=5 => self.choose(SIDES[step].0),
            6 => {
                println!("PERSPECTIVE SIDES PASS six sides, seen without perspective");
                self.choose(ViewAxis::Right);
            }
            7 => self.with(|this| this.send("orbit 20 -20")),
            8 => {
                let view = seen.unwrap();
                assert!(!view.orthogonal && view.axis.is_empty(), "{view:?}");
                assert!(!near(view.look, [-1., 0., 0.], 0.05) && near(view.look, [-1., 0., 0.], 0.2), "it turns on from the side: {view:?}");
                println!("PERSPECTIVE TURN PASS a drag turns on from the side, in perspective");
                self.choose(ViewAxis::Orthogonal);
            }
            9 => {
                assert!(seen.unwrap().orthogonal, "{seen:?}");
                self.with(|this| this.send("orbit 60 40"));
            }
            10 => {
                let view = seen.unwrap();
                assert!(view.orthogonal && view.axis == "orthogonal" && !near(view.look, [-1., 0., 0.], 0.2), "{view:?}");
                self.picture();
                println!("PERSPECTIVE ORTHOGONAL PASS this projection stays when the view turns");
                self.choose(ViewAxis::Perspective);
            }
            11 => {
                let view = seen.unwrap();
                assert!(!view.orthogonal && view.origin > 5., "{view:?}");
                test_key("o", self.window, self.cx);
            }
            12 => {
                assert!(seen.unwrap().origin < 1., "{seen:?}");
                self.picture();
                demo::clip_end();
                println!("PERSPECTIVE ORIGIN PASS O puts the origin of the world at the center");
                self.with(|this| {
                    this.set_view_count(2, 2.);
                    this.set_view_axis(ViewAxis::Rear);
                });
            }
            13 => {
                let axes = self.with(|this| this.views.iter().map(|view| view.axis.clone()).collect::<Vec<_>>());
                assert_eq!(axes, ["rear", "top"], "only the active view turns");
                println!("PERSPECTIVE TWO PASS the other view keeps its side");
            }
            _ => unreachable!(),
        }
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut seen: Option<ViewRow> = None;
            for step in 0..STEPS {
                cx.update(|window, cx| {
                    Perspective { entity: &entity, window, cx }.step(step, seen.as_ref());
                    window.refresh();
                })
                .unwrap();
                // Asking for the views already there makes Godot say how they are.
                entity
                    .update(cx, |this, _| {
                        this.views.clear();
                        let count = if step >= 12 { 2 } else { 1 };
                        this.send(&format!("views {count} 2"));
                    })
                    .unwrap();
                loop {
                    cx.background_executor().timer(Duration::from_millis(50)).await;
                    seen = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "perspective step {step}: {}", this.status);
                            this.views.get(this.active_view).cloned()
                        })
                        .unwrap();
                    if seen.is_some() {
                        break;
                    }
                }
                // The menu bar learns it as the window draws.
                cx.update(|window, cx| window.draw(cx).clear(cx)).unwrap();
                cx.background_executor().timer(Duration::from_millis(if demo::enabled() { 500 } else { 150 })).await;
            }
            println!("PERSPECTIVE PASS");
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
