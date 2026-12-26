//! The `cells-edit` mode, with real clicks: a line of tiles, cells selected,
//! moved, cut, copied and pasted on another layer, tiles drawn at random, a
//! fill that reaches everywhere and a pattern taken from the view. Godot then
//! writes the scene again, line for line.

use super::cells::cells_of;
use super::materials::Test;
use crate::{TestInput, Workbench, demo, run_test_input, test_key};
use gpui::{App, Modifiers, WeakEntity, Window};
use std::time::{Duration, Instant};

const STEPS: usize = 28;

impl Test<'_> {
    /// The tiles of a layer, as (x, y, atlas x, atlas y).
    fn layer_tiles(&mut self, name: &str) -> Vec<[i64; 4]> {
        let text = self.text();
        let section = text.split_once(&format!("[node name=\"{name}\"")).expect("the layer").1;
        cells_of(section.split("\n[").next().unwrap()).into_iter().map(|[x, y, _, ax, ay, _]| [x, y, ax, ay]).collect()
    }

    #[track_caller]
    fn green(&mut self, places: &[(i64, i64)]) {
        let mut wanted: Vec<[i64; 4]> = places.iter().map(|&(x, y)| [x, y, 1, 0]).collect();
        wanted.push([0, 0, 0, 0]);
        wanted.sort_unstable();
        assert_eq!(self.layer_tiles("Ground"), wanted, "{}", self.with(|this| this.status.clone()));
    }

    fn drag_cells(&mut self, from: (i64, i64), to: (i64, i64), modifiers: Modifiers) {
        let (start, end) = (self.cell(from.0, from.1), self.cell(to.0, to.1));
        let middle = gpui::point((start.x + end.x) / 2., (start.y + end.y) / 2.);
        self.glide(&[start, middle, end], modifiers);
    }

    fn painted_layer(&mut self) -> String {
        self.with(|this| this.painted().to_owned())
    }

    fn cells_edit_step(&mut self, step: usize) -> bool {
        let none = Modifiers::default();
        let line = [(0, 2), (1, 3), (2, 4)];
        let column = [(-4, 2), (-4, 3), (-4, 4)];
        let both = [&line[..], &column[..]].concat();
        let moved = [(2, 2), (3, 3), (4, 4)];
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Ground")) {
                    return false;
                }
                self.press("cells:open");
            }
            1 => {
                if !self.with(|this| this.palette_ready()) {
                    return false;
                }
                self.with(|this| this.send("frame"));
                self.choose_tiles([1, 0], [1, 0]);
                demo::clip("tile-selection");
                self.press("cells:line");
                self.drag_cells((0, 2), (2, 4), none);
            }
            2 => {
                self.green(&line);
                test_key("d", self.window, self.cx);
                self.drag_cells((-4, 2), (-4, 4), Modifiers::shift());
            }
            3 => {
                self.green(&both);
                println!("CELLS-EDIT LINE PASS with its tool, then with ⇧");
                test_key("s", self.window, self.cx);
                self.drag_cells((0, 1), (2, 5), none);
            }
            4 => {
                assert_eq!(self.with(|this| this.cells_chosen()), 3, "only cells that hold a tile");
                self.drag_cells((-4, 2), (-4, 3), Modifiers::shift());
            }
            5 => {
                assert_eq!(self.with(|this| this.cells_chosen()), 5, "⇧ adds");
                self.drag_cells((-5, 2), (-4, 4), Modifiers::command());
            }
            6 => {
                assert_eq!(self.with(|this| this.cells_chosen()), 3, "⌘ takes away");
                self.drag_cells((1, 3), (3, 3), none);
            }
            7 => {
                self.green(&[&moved[..], &column[..]].concat());
                self.with(|this| this.history(false));
            }
            8 => {
                self.green(&both);
                // The selection came back with the cells.
                run_test_input(TestInput::Shortcut("delete"), self.window, self.cx);
            }
            9 => {
                self.green(&column);
                self.with(|this| assert!(this.nodes.iter().any(|row| row.path == "Ground"), "Delete means the cells, not the layer"));
                self.with(|this| this.history(false));
            }
            10 => {
                self.green(&both);
                println!("CELLS-EDIT MOVE PASS a selection moved, undone, and deleted");
                test_key("cmd-x", self.window, self.cx);
            }
            11 => {
                self.green(&column);
                test_key("cmd-v", self.window, self.cx);
            }
            12 => {
                // The middle of the copied cells follows the pointer.
                self.drag_cells((3, 3), (3, 3), none);
            }
            13 => {
                self.green(&[&moved[..], &column[..]].concat());
                self.press("cells:layer-down");
            }
            14 => {
                if self.painted_layer() != "Deco" || !self.with(|this| this.palette_ready()) {
                    return false;
                }
                test_key("cmd-v", self.window, self.cx);
            }
            15 => self.drag_cells((-2, 3), (-2, 3), none),
            16 => {
                assert_eq!(self.layer_tiles("Deco"), [[-3, 2, 1, 0], [-2, 3, 1, 0], [-1, 4, 1, 0]]);
                println!("CELLS-EDIT PASTE PASS cut, pasted, and pasted again on the next layer");
                demo::clip_end();
                self.choose_tiles([0, 0], [1, 1]);
                self.press("cells:random");
                test_key("r", self.window, self.cx);
                self.drag_cells((-4, -2), (4, -1), none);
            }
            17 => {
                let tiles: Vec<[i64; 4]> = self.layer_tiles("Deco").into_iter().filter(|cell| cell[1] < 0).collect();
                assert_eq!(tiles.len(), 18, "every cell has a tile");
                assert!(tiles.iter().all(|cell| cell[2..] != [1, 1]), "a tile that weighs nothing is never drawn: {tiles:?}");
                let kinds: std::collections::HashSet<[i64; 2]> = tiles.iter().map(|cell| [cell[2], cell[3]]).collect();
                assert!(kinds.len() > 1, "{tiles:?}");
                self.with(|this| this.history(false));
            }
            18 => {
                self.fill("cells:scattering", "1");
                self.drag_cells((-4, -2), (4, -1), none);
            }
            19 => {
                let count = self.layer_tiles("Deco").iter().filter(|cell| cell[1] < 0).count();
                assert!((1..18).contains(&count), "some cells stay empty: {count}");
                println!("CELLS-EDIT RANDOM PASS tiles by their weight, with empty cells");
                self.press("cells:random");
                self.with(|this| this.history(false));
            }
            20 => {
                test_key("pageup", self.window, self.cx);
            }
            21 => {
                if self.painted_layer() != "Ground" || !self.with(|this| this.palette_ready()) {
                    return false;
                }
                self.choose_tiles([0, 1], [0, 1]);
                test_key("b", self.window, self.cx);
                self.press("cells:everywhere");
                self.drag_cells((-4, 2), (-4, 2), none);
            }
            22 => {
                assert_eq!(self.layer_tiles("Ground").iter().filter(|cell| cell[2..] == [0, 1]).count(), 6, "those that do not touch too");
                self.with(|this| this.history(false));
            }
            23 => {
                test_key("d", self.window, self.cx);
                self.drag_cells((2, 2), (4, 4), Modifiers::command());
            }
            24 => self.drag_cells((-2, -2), (-2, -2), none),
            25 => {
                let ground = self.layer_tiles("Ground");
                assert!([[-2, -2, 1, 0], [-1, -1, 1, 0], [0, 0, 1, 0]].iter().all(|cell| ground.contains(cell)), "{ground:?}");
                println!("CELLS-EDIT PATTERN PASS three tiles taken from the view and painted at once");
                test_key("s", self.window, self.cx);
                self.drag_cells((-4, 2), (-4, 4), none);
            }
            26 => {
                assert_eq!(self.with(|this| this.cells_chosen()), 3);
                test_key("escape", self.window, self.cx);
            }
            27 => {
                self.with(|this| assert!(this.painting() && this.cells_chosen() == 0, "Escape first drops the selection"));
                test_key("escape", self.window, self.cx);
                assert!(self.with(|this| !this.painting() && this.save()));
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            while step < STEPS {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "cells-edit step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some()
                        })
                        .unwrap();
                    if !waiting && (Test { entity: &entity, window, cx }).cells_edit_step(step) {
                        step += 1;
                        window.refresh();
                    }
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
