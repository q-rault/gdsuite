//! The `cells` mode, with real clicks: the tiles of a TileMapLayer painted,
//! filled, erased, turned and picked, then the meshes of a GridMap on two
//! floors. Godot then writes both scenes again, line for line.

use super::materials::Test;
use crate::previews::decode_base64;
use crate::{TestInput, Workbench, run_test_input, test_key};
use gpui::{App, Pixels, Point, WeakEntity, Window, point, px};
use std::path::Path;
use std::time::{Duration, Instant};

/// x, y, source, atlas x, atlas y, alternative.
pub(super) type Cell = [i64; 6];
/// x, y, z, mesh, orientation.
type Block = [i64; 5];

/// The cells written in a text, by place.
pub(super) fn cells_of(text: &str) -> Vec<Cell> {
    let Some((_, value)) = text.split_once("tile_map_data = PackedByteArray(") else {
        return Vec::new();
    };
    let value = value.split(')').next().unwrap();
    let bytes: Vec<u8> = match value.strip_prefix('"') {
        Some(packed) => decode_base64(packed.trim_end_matches('"')).expect("base64"),
        None => value.split(", ").map(|byte| byte.parse().expect("a byte")).collect(),
    };
    let mut cells: Vec<Cell> = bytes[2..]
        .chunks(12)
        .map(|cell| {
            let word = |index: usize| u16::from_le_bytes([cell[index * 2], cell[index * 2 + 1]]);
            [i64::from(word(0) as i16), i64::from(word(1) as i16), word(2).into(), word(3).into(), word(4).into(), word(5).into()]
        })
        .collect();
    cells.sort();
    cells
}

const QUARTER_TURN: i64 = 16384 | 4096;

impl Test<'_> {
    /// Clicks a control of the view's header or of the palette.
    pub(super) fn press(&mut self, name: &str) {
        self.window.draw(self.cx).clear(self.cx);
        let at = self.with(|this| *this.properties.verify_points.get(name).unwrap_or_else(|| panic!("{name} was not drawn")));
        let view = self.with(|this| this.view);
        assert!(at.x > view.left() && at.x < view.right(), "{name} is outside the view: {at:?} in {view:?}");
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    pub(super) fn choose_tiles(&mut self, from: [i64; 2], to: [i64; 2]) {
        self.window.draw(self.cx).clear(self.cx);
        let (start, end) = self.with(|this| (this.palette_tile(from), this.palette_tile(to)));
        if from == to {
            run_test_input(TestInput::Click(start), self.window, self.cx);
        } else {
            self.drag(start, end, false);
        }
    }

    /// The pixel of a cell. The framed view shows the first cell at its center, twice as large.
    pub(super) fn cell(&mut self, x: i64, y: i64) -> Point<Pixels> {
        self.window.draw(self.cx).clear(self.cx);
        let scale = self.window.scale_factor();
        self.with(|this| this.view.center()) + point(px(x as f32 * 32. / scale), px(y as f32 * 32. / scale))
    }

    pub(super) fn paint(&mut self, from: (i64, i64), to: (i64, i64), cancel: bool) {
        let (start, end) = (self.cell(from.0, from.1), self.cell(to.0, to.1));
        if from == to && !cancel {
            run_test_input(TestInput::Click(start), self.window, self.cx);
        } else {
            self.drag(start, end, cancel);
        }
    }

    pub(super) fn tiles(&mut self) -> Vec<Cell> {
        cells_of(&self.text())
    }

    /// The tiles on some rows, as (x, y, atlas x, atlas y, alternative).
    fn rows(&mut self, from: i64, to: i64) -> Vec<[i64; 5]> {
        self.tiles()
            .into_iter()
            .filter(|cell| (from..=to).contains(&cell[1]))
            .map(|[x, y, _, ax, ay, alternative]| [x, y, ax, ay, alternative])
            .collect()
    }

    fn blocks(&mut self) -> Vec<Block> {
        let text = self.text();
        let Some((_, value)) = text.split_once("\"cells\": PackedInt32Array(") else {
            return Vec::new();
        };
        let numbers: Vec<i64> = value.split(')').next().unwrap().split(", ").map(|number| number.parse().expect("a number")).collect();
        let mut blocks: Vec<Block> = numbers
            .chunks(3)
            .map(|cell| {
                let word = |value: i64, shift: u32| i64::from((value >> shift) as u16 as i16);
                [word(cell[0], 0), word(cell[0], 16), word(cell[1], 0), cell[2] & 0xffff, (cell[2] >> 16) & 0xff]
            })
            .collect();
        blocks.sort();
        blocks
    }

    /// A place of the 3D view, from its center.
    fn place(&mut self, x: f32, y: f32) -> Point<Pixels> {
        self.window.draw(self.cx).clear(self.cx);
        self.with(|this| this.view.center()) + point(px(x), px(y))
    }

    fn paint_step(&mut self, step: usize, before: &mut Vec<Block>) -> bool {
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
                self.paint((2, 0), (2, 0), false);
            }
            2 => {
                self.holds("[gd_scene format=3]\n");
                self.holds("tile_map_data = PackedByteArray(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0)\n");
                self.paint((0, 2), (5, 2), false);
            }
            3 => {
                self.holds("[gd_scene format=4]\n");
                assert_eq!(self.rows(2, 2), (0..6).map(|x| [x, 2, 1, 0, 0]).collect::<Vec<_>>(), "a fast stroke has no holes");
                self.with(|this| this.history(false));
            }
            4 => {
                self.holds("[gd_scene format=3]\n");
                assert_eq!(self.tiles().len(), 2, "undone");
                self.with(|this| this.history(true));
            }
            5 => {
                assert_eq!(self.tiles().len(), 8, "redone");
                println!("CELLS PAINT PASS a click, then a stroke, undone and redone");
                test_key("r", self.window, self.cx);
                self.paint((0, 4), (2, 5), false);
            }
            6 => {
                assert_eq!(self.rows(4, 5).len(), 6);
                self.choose_tiles([1, 1], [1, 1]);
                test_key("b", self.window, self.cx);
                self.paint((1, 4), (1, 4), false);
            }
            7 => {
                assert!(self.rows(4, 5).iter().all(|tile| tile[2..] == [1, 1, 0]), "the rectangle is filled");
                assert_eq!(self.tiles().len(), 14);
                println!("CELLS SHAPES PASS a rectangle, then a fill that stays in it");
                test_key("d", self.window, self.cx);
                test_key("e", self.window, self.cx);
                self.paint((1, 2), (2, 2), false);
            }
            8 => {
                assert_eq!(self.rows(2, 2).len(), 4, "two tiles erased");
                test_key("e", self.window, self.cx);
                self.choose_tiles([0, 0], [1, 1]);
                self.paint((4, 4), (4, 4), false);
            }
            9 => {
                assert_eq!(self.rows(4, 5)[6..], [[4, 4, 0, 0, 0], [4, 5, 0, 1, 0], [5, 4, 1, 0, 0], [5, 5, 1, 1, 0]], "four tiles at once");
                self.choose_tiles([0, 0], [1, 0]);
                test_key("x", self.window, self.cx);
                self.paint((-3, 2), (-3, 2), false);
            }
            10 => {
                assert_eq!(self.rows(2, 3)[..2], [[-3, 2, 0, 0, QUARTER_TURN], [-3, 3, 1, 0, QUARTER_TURN]], "the pattern turns with its tiles");
                println!("CELLS PATTERN PASS several tiles at once, then turned");
                test_key("p", self.window, self.cx);
                self.paint((0, 4), (0, 4), false);
                *before = Vec::new();
            }
            11 => {
                // The picker changed the brush, not the scene.
                self.paint((-3, 0), (-3, 0), false);
            }
            12 => {
                assert_eq!(self.rows(0, 0)[0], [-3, 0, 1, 1, 0], "the picked tile");
                let text = self.text();
                self.paint((-5, -2), (5, -2), true);
                assert_eq!(self.text(), text);
            }
            13 => {
                assert!(self.rows(-2, -2).is_empty(), "Escape drops the stroke");
                assert!(self.with(|this| this.painting() && this.save()));
                println!("CELLS PICKER PASS a tile taken from the view, and a stroke dropped");
                self.with(|this| this.open_tab(Path::new("cells/blocks.tscn"))).unwrap();
            }
            14 => {
                assert!(!self.with(|this| this.painting()), "another scene");
                self.with(|this| this.select("Blocks", false));
            }
            15 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Blocks")) {
                    return false;
                }
                self.with(|this| this.send("frame"));
                self.press("cells:open");
            }
            16 => {
                if !self.with(|this| this.palette_ready()) {
                    return false;
                }
                assert_eq!(self.blocks().len(), 1);
                self.press("cells:item:7");
                let at = self.place(-60., 40.);
                run_test_input(TestInput::Click(at), self.window, self.cx);
            }
            17 => {
                let blocks = self.blocks();
                assert!(blocks.len() == 2 && blocks.iter().any(|block| block[1] == 0 && block[3..] == [7, 0]), "{blocks:?}");
                *before = blocks;
                test_key("s", self.window, self.cx);
                let at = self.place(80., 60.);
                run_test_input(TestInput::Click(at), self.window, self.cx);
            }
            18 => {
                let new: Vec<Block> = self.blocks().into_iter().filter(|block| !before.contains(block)).collect();
                // Godot's number for a quarter turn around Y.
                assert!(new.len() == 1 && new[0][3..] == [7, 16], "{new:?}");
                *before = self.blocks();
                self.press("cells:floor-up");
                test_key("r", self.window, self.cx);
                let (start, end) = (self.place(-90., 20.), self.place(20., 60.));
                self.drag(start, end, false);
            }
            19 => {
                let new: Vec<Block> = self.blocks().into_iter().filter(|block| !before.contains(block)).collect();
                assert!(new.len() > 1 && new.iter().all(|block| block[1] == 1), "a rectangle on the floor above: {new:?}");
                println!("CELLS MESHES PASS a mesh, turned, and a rectangle one floor up");
                self.with(|this| this.history(false));
            }
            20 => {
                assert_eq!(self.blocks(), *before, "undone");
                self.with(|this| this.history(true));
            }
            21 => {
                assert!(self.with(|this| this.painting()), "the palette stays open");
                assert!(self.with(|this| this.save()));
                test_key("escape", self.window, self.cx);
                assert!(!self.with(|this| this.painting()));
                self.with(|this| assert_eq!(this.selected_paths.as_slice(), ["Blocks"], "Escape first ends the painting"));
                println!("CELLS HISTORY PASS undone and redone with the palette open");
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
            let mut before = Vec::new();
            while step < 22 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "cells step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some()
                        })
                        .unwrap();
                    if !waiting && (Test { entity: &entity, window, cx }).paint_step(step, &mut before) {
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
