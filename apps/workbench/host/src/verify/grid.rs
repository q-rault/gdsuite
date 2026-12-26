//! The `grid` mode: the grid and the axes of the origin, read in Godot's
//! pixels. Hidden and shown with real clicks and with Godot's key, in one and
//! four views, through a camera of the scene, then after a restart of Godot.

use crate::commands::Command;
use crate::messages::GuidesRow;
use crate::{TestInput, Workbench, revival, run_test_input, test_key};
use gpui::{App, WeakEntity, Window};
use std::time::{Duration, Instant};

const STEPS: usize = 14;
const ORIGIN: &str = "header-entry:Afficher l’origine";

struct Grid<'a> {
    entity: &'a WeakEntity<Workbench>,
    window: &'a mut Window,
    cx: &'a mut App,
}

/// Almost every pixel that changed is where the guide is.
fn mostly(part: usize, row: GuidesRow) -> bool {
    row.changed > 300 && part * 100 >= row.changed * 95
}

impl Grid<'_> {
    fn with<R>(&mut self, read: impl FnOnce(&mut Workbench) -> R) -> R {
        self.entity.update(self.cx, |this, _| read(this)).unwrap()
    }

    fn press(&mut self, name: &str) {
        self.with(|this| this.test.points.clear());
        self.window.draw(self.cx).clear(self.cx);
        let at = self.with(|this| *this.test.points.get(name).unwrap_or_else(|| panic!("{name} was not drawn")));
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn key(&mut self, command: Command) {
        let key = self.with(|this| this.key_equivalents.apply(command.shortcuts(this.keymap())[0]));
        self.window.draw(self.cx).clear(self.cx);
        test_key(&key, self.window, self.cx);
    }

    fn origin(&mut self) {
        self.press("header:Viewport:Affichage");
        self.press(ORIGIN);
    }

    fn guides(&mut self) -> (bool, bool) {
        self.with(|this| this.layout.guides())
    }

    fn step(&mut self, step: usize, seen: &[GuidesRow]) {
        match step {
            0 => {
                assert_eq!(self.guides(), (true, true));
                // Above the ground and away from the blocks, where most of the grid shows.
                self.with(|this| {
                    this.send("orbit 0 30");
                    this.send("zoom 5");
                });
            }
            1 => {
                assert_eq!(seen.len(), 1);
            }
            2 => {
                // The probe waits for the last image of the reflections. The next one asks for as many again.
                assert_eq!(seen[0].changed, 0, "the light still changes after the last image");
                println!("GRID LIGHT PASS the reflections are complete without a gesture");
                self.key(Command::ShowGrid);
            }
            3 => {
                assert_eq!(self.guides(), (true, false));
                assert!(mostly(seen[0].lines, seen[0]), "{seen:?}");
                println!("GRID LINES PASS {} of {} pixels on the lines", seen[0].lines, seen[0].changed);
                self.origin();
            }
            4 => {
                assert_eq!(self.guides(), (false, false));
                assert!(mostly(seen[0].axes, seen[0]), "{seen:?}");
                println!("GRID AXES PASS {} of {} pixels on the axes", seen[0].axes, seen[0].changed);
                self.origin();
            }
            5 => {
                assert!(mostly(seen[0].axes, seen[0]), "{seen:?}");
                self.key(Command::ShowGrid);
                self.key(Command::Views(4));
            }
            6 => {
                assert_eq!(self.guides(), (true, true));
                assert_eq!(seen.len(), 4);
            }
            7 => self.key(Command::ShowGrid),
            8 => {
                assert!(seen.iter().all(|row| mostly(row.lines, *row)), "{seen:?}");
                println!("GRID VIEWS PASS {seen:?}");
                self.with(|this| this.set_camera_view("ViewsCamera"));
            }
            9 => self.key(Command::ShowGrid),
            10 => {
                assert_eq!(seen[0].changed, 0, "a camera of the scene shows the game");
                assert!(seen[1..].iter().all(|row| mostly(row.lines, *row)), "{seen:?}");
                println!("GRID CAMERA PASS a view through a camera of the scene has no guide");
                self.key(Command::ShowGrid);
                self.key(Command::Views(1));
                self.with(|this| {
                    this.set_camera_view("");
                    this.engine.kill();
                });
            }
            11 => {
                self.with(|this| assert!(this.revival.state == revival::State::Running, "{}", this.status));
            }
            12 => {
                assert_eq!(self.guides(), (true, false));
                self.key(Command::ShowGrid);
            }
            13 => {
                assert!(mostly(seen[0].lines, seen[0]), "{seen:?}");
                println!("GRID RESTART PASS the new preview kept the grid hidden");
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
            let mut seen = vec![];
            for step in 0..STEPS {
                cx.update(|window, cx| {
                    Grid { entity: &entity, window, cx }.step(step, &seen);
                    window.refresh();
                })
                .unwrap();
                if step + 1 == STEPS {
                    break;
                }
                // What Godot draws once the step is done, compared with what it drew before.
                let mut asked = false;
                loop {
                    cx.background_executor().timer(Duration::from_millis(if asked { 50 } else { 300 })).await;
                    let rows = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(80), "grid step {step}: {}", this.status);
                            if asked {
                                return this.guides_seen.take();
                            }
                            if !this.busy() && !this.revival.active() && (step != 10 || !this.revival.stops.is_empty()) {
                                this.send("guides_probe");
                                asked = true;
                            }
                            None
                        })
                        .unwrap();
                    if let Some(rows) = rows {
                        seen = rows;
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_millis(if crate::demo::enabled() { 900 } else { 0 })).await;
            }
            println!("GRID PASS");
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
