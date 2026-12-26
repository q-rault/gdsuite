//! The `tileset` mode, with real clicks: a TileSet made from an image dragged
//! from Fichiers, its layers, terrains, collisions and tiles, then a TileSet
//! of its own file whose terrain joins on the map. Godot then writes every
//! file again, line for line.

use super::materials::Test;
use crate::layout::Panel;
use crate::{TestInput, Workbench, run_test_input, test_key};
use gpui::{App, Modifiers, MouseButton, MouseUpEvent, PlatformInput, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const TILES: &str = "res://tileset/sol.tres";

impl Test<'_> {
    fn bit(&mut self, at: [i64; 2], away: [f32; 2]) -> gpui::Point<gpui::Pixels> {
        self.window.draw(self.cx).clear(self.cx);
        self.with(|this| this.tile_set_bit(at, away))
    }

    fn drag_tiles(&mut self, from: [i64; 2], to: [i64; 2], large: bool) {
        let (start, end) = (self.bit(from, [0.; 2]), self.bit(to, [0.; 2]));
        run_test_input(TestInput::Drag { start, end, cancel: false, snap: large }, self.window, self.cx);
    }

    fn right_press(&mut self, at: gpui::Point<gpui::Pixels>) {
        self.right_click(at);
        let up = MouseUpEvent { button: MouseButton::Right, position: at, modifiers: Modifiers::default(), click_count: 1 };
        self.window.dispatch_event(PlatformInput::MouseUp(up), self.cx);
    }

    #[track_caller]
    fn lacks(&mut self, line: &str) {
        let text = self.text();
        assert!(!text.contains(line), "{line} should be gone: {text}");
    }

    fn sol(&mut self) -> String {
        self.with(|this| this.document.file_text(TILES)).unwrap()
    }

    fn tile_set_step(&mut self, step: usize) -> bool {
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Ground")) {
                    return false;
                }
                self.hit("tileset:open");
            }
            1 => self.hit("tileset:create"),
            2 => {
                self.holds("[sub_resource type=\"TileSet\"");
                self.with(|this| this.files.open_folder(Path::new("tileset")));
                let start = self.file_place("tiles.png");
                let end = self.with(|this| this.properties.verify_points["tileset:drop"]);
                run_test_input(TestInput::BoxPreview { start, end }, self.window, self.cx);
                self.window.draw(self.cx).clear(self.cx);
                run_test_input(TestInput::Release(end), self.window, self.cx);
            }
            3 => {
                self.holds("sources/0 = SubResource(\"TileSetAtlasSource_");
                self.holds("5:2/0 = 0\n");
                self.lacks("4:3/0");
                println!("TILESET SOURCE PASS a tile for each part of the image that shows something");
                self.entity.update(self.cx, |this, cx| this.expand_panel(Panel::TileSet, cx)).unwrap();
                self.hit("tileset:view:Layers");
                // Two changes at once: the second waits for the first.
                self.hit("tileset:physics:add");
                self.window.draw(self.cx).clear(self.cx);
                self.hit("tileset:custom_data:add");
            }
            4 => {
                self.fill("tileset:CollisionLayer(0)", "1, 3");
                self.fill("tileset:CustomName(0)", "dureté");
                self.hit("tileset:type:0");
            }
            5 => {
                for line in ["physics_layer_0/collision_layer = 5\n", "custom_data_layer_0/name = \"dureté\"\n", "custom_data_layer_0/type = 2\n"] {
                    self.holds(line);
                }
                println!("TILESET LAYERS PASS a collision layer and a number for each tile");
                self.hit("tileset:view:Terrains");
                self.hit("tileset:terrain_set:add");
            }
            6 => self.hit("tileset:mode:0"),
            7 => self.hit("tileset:mode:0"),
            8 => {
                self.holds("terrain_set_0/mode = 2\n");
                self.fill("tileset:TerrainName(0, 0)", "Herbe");
                self.fill("tileset:TerrainColor(0, 0)", "#5FA84A");
                self.drag_tiles([1, 0], [2, 0], false);
            }
            9 => {
                self.holds("terrain_set_0/terrain_0/name = \"Herbe\"\n");
                self.holds("1:0/0/terrain_set = 0\n1:0/0/terrain = 0\n1:0/0/terrains_peering_bit/right_side = 0\n2:0/0 = 0\n");
                self.holds("2:0/0/terrain = 0\n2:0/0/terrains_peering_bit/left_side = 0\n3:0/0 = 0\n");
                let left = self.bit([2, 0], [-0.33, 0.]);
                self.right_press(left);
            }
            10 => {
                self.lacks("left_side");
                self.with(|this| this.history(false));
            }
            11 => {
                self.holds("left_side");
                self.with(|this| this.history(true));
            }
            12 => {
                self.lacks("left_side");
                println!("TILESET TERRAINS PASS painted on the tiles in one stroke, erased, undone and redone");
                self.hit("tileset:view:Collisions");
                let (from, to) = (self.bit([0, 1], [0.; 2]), self.bit([1, 1], [0.; 2]));
                self.drag(from, to, false);
                self.hit("tileset:polygon:full");
            }
            13 => {
                for tile in ["0:1", "1:1"] {
                    self.holds(&format!("{tile}/0/physics_layer_0/polygon_0/points = PackedVector2Array(-8, -8, 8, -8, 8, 8, -8, 8)\n"));
                }
                self.window.draw(self.cx).clear(self.cx);
                let (start, end) = self.with(|this| (this.tile_set_shape([-8., -8.]), this.tile_set_shape([-8., 0.])));
                self.drag(start, end, false);
            }
            14 => {
                self.holds("0:1/0/physics_layer_0/polygon_0/points = PackedVector2Array(-8, 0, 8, -8, 8, 8, -8, 8)\n");
                self.window.draw(self.cx).clear(self.cx);
                let corner = self.with(|this| this.tile_set_shape([8., -8.]));
                self.right_press(corner);
            }
            15 => {
                self.holds("0:1/0/physics_layer_0/polygon_0/points = PackedVector2Array(-8, 0, 8, 8, -8, 8)\n");
                self.hit("tileset:polygon:one_way");
            }
            16 => {
                self.holds("polygon_0/one_way = true\n");
                println!("TILESET COLLISIONS PASS a whole tile, then a point moved and another removed");
                self.hit("tileset:view:Tiles");
                let tile = self.bit([3, 1], [0.; 2]);
                run_test_input(TestInput::Click(tile), self.window, self.cx);
                self.fill("tileset:Tile(Probability)", "1/2");
                self.fill("tileset:CustomData(0)", "7");
                self.hit("tileset:version:add");
            }
            17 => {
                self.holds("3:1/0/probability = 0.5\n");
                self.holds("3:1/0/custom_data_0 = 7\n");
                self.hit("tileset:version:1");
                self.hit("tileset:flip_h");
            }
            18 => {
                self.holds("3:1/next_alternative_id = 2\n3:1/0 = 0\n");
                self.holds("3:1/1 = 1\n3:1/1/flip_h = true\n");
                // The four tiles of the tree make way for one large tile.
                self.drag_tiles([4, 0], [5, 1], false);
                run_test_input(TestInput::Shortcut("delete"), self.window, self.cx);
            }
            19 => {
                self.lacks("4:0/0");
                self.with(|this| assert!(this.nodes.iter().any(|row| row.path == "Ground"), "Delete means the tiles, not the node"));
                self.drag_tiles([4, 0], [5, 1], true);
            }
            20 => {
                self.holds("4:0/size_in_atlas = Vector2i(2, 2)\n4:0/0 = 0\n");
                println!("TILESET TILES PASS values, a mirrored version, and a large tile in place of four");
                assert!(self.with(|this| this.save()));
                self.with(|this| this.open_tab(Path::new("tileset/level.tscn"))).unwrap();
            }
            21 => self.with(|this| this.select("Ground", false)),
            22 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Ground")) {
                    return false;
                }
                self.hit("tileset:view:Terrains");
                self.fill("tileset:TerrainName(0, 0)", "Prairie");
            }
            23 => {
                assert!(self.sol().contains("terrain_set_0/terrain_0/name = \"Prairie\"\n"), "{}", self.sol());
                assert_eq!(self.with(|this| this.document.changed_files().len()), 1, "the scene waits with its file");
                self.with(|this| this.history(false));
            }
            24 => {
                assert!(self.sol().contains("name = \"Herbe\"\n"));
                self.with(|this| this.history(true));
            }
            25 => {
                assert!(self.sol().contains("name = \"Prairie\"\n"));
                println!("TILESET FILE PASS a TileSet in its own file, with the scene's history");
                self.hit("tileset:open");
                self.press("cells:open");
            }
            26 => {
                if !self.with(|this| this.palette_ready()) {
                    return false;
                }
                self.with(|this| this.send("frame"));
                self.press("cells:terrains");
                test_key("r", self.window, self.cx);
                self.paint((-2, 1), (0, 3), false);
            }
            27 => {
                // Each tile has the sides of its number: right 1, bottom 2, left 4, top 8.
                assert_eq!(self.joined(1, 3), [[3, 7, 14], [11, 15, 14], [9, 13, 12]], "every side meets its neighbour, and the cell that was there");
                test_key("d", self.window, self.cx);
                test_key("e", self.window, self.cx);
                self.paint((-1, 2), (-1, 2), false);
            }
            28 => {
                assert_eq!(self.joined(1, 3), [[3, 5, 14], [10, -1, 10], [9, 5, 12]], "the hole has sides around it");
                test_key("e", self.window, self.cx);
                self.press("cells:path");
                self.paint((2, 1), (2, 3), false);
            }
            29 => {
                assert_eq!(self.column(2, 1, 3), [2, 10, 8], "a path joins what it goes through");
                self.press("cells:connect");
                self.paint((1, 2), (1, 2), false);
            }
            30 => {
                assert_eq!((self.column(1, 2, 2), self.column(2, 1, 3)), (vec![5], vec![2, 14, 8]), "a cell joins both sides");
                println!("TILESET MAP PASS a terrain painted, opened, and followed along a path");
                self.with(|this| this.history(false));
            }
            31 => {
                assert_eq!(self.column(1, 2, 2), [-1]);
                self.with(|this| this.history(true));
            }
            32 => assert!(self.with(|this| this.save()) && !self.with(|this| this.document.dirty())),
            _ => unreachable!(),
        }
        true
    }

    /// The number of each tile, from its place in the image: -1 for no tile.
    fn column(&mut self, x: i64, from: i64, to: i64) -> Vec<i64> {
        let tiles = self.tiles();
        (from..=to).map(|y| tiles.iter().find(|tile| tile[..2] == [x, y]).map_or(-1, |tile| tile[3] + 4 * tile[4])).collect()
    }

    fn joined(&mut self, from: i64, to: i64) -> Vec<Vec<i64>> {
        let columns: Vec<_> = (-2..=0).map(|x| self.column(x, from, to)).collect();
        (0..columns[0].len()).map(|row| columns.iter().map(|column| column[row]).collect()).collect()
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            while step < 33 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "tileset step {step}: {}", this.status);
                            let shown = this.panel_shown(Panel::TileSet) && this.tile_layer().is_some();
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || shown && !this.tile_set_settled()
                        })
                        .unwrap();
                    if !waiting && (Test { entity: &entity, window, cx }).tile_set_step(step) {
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
