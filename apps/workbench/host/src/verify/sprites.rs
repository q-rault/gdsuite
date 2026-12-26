//! The `sprites` mode, with real clicks: the animations of an AnimatedSprite2D
//! made from a sheet and from an image, then a SpriteFrames of its own file.
//! The `region` mode: the region of a sprite, the margins of a NinePatchRect
//! and the region of an AtlasTexture. Godot then writes every file again,
//! line for line.

use super::materials::Test;
use crate::{TestInput, Workbench, demo, run_test_input, test_key, test_text};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const FILE: &str = "res://sprites/coin.tres";
const SPRITES: usize = 26;
const REGION: usize = 15;

impl Test<'_> {
    /// Presses, goes through these places and lets go, with a key held or not.
    pub(super) fn glide(&mut self, places: &[Point<Pixels>], modifiers: Modifiers) {
        let (button, first, last) = (MouseButton::Left, places[0], places[places.len() - 1]);
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: first, modifiers, click_count: 1, ..Default::default() }), self.cx);
        for position in places.iter().copied().chain([last]) {
            self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(button), modifiers }), self.cx);
            self.window.draw(self.cx).clear(self.cx);
            if demo::recording() {
                demo::frame(self.window, 120, Some(position));
            }
        }
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: last, modifiers, click_count: 1 }), self.cx);
        self.look(500);
    }

    pub(super) fn look(&mut self, time: u32) {
        self.window.draw(self.cx).clear(self.cx);
        if demo::recording() {
            demo::frame(self.window, time, None);
        }
    }

    /// Where pixels of the cut image are.
    fn cut(&mut self, places: &[[f64; 2]]) -> Vec<Point<Pixels>> {
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
        self.with(|this| assert!(this.sprites.cutter.is_some(), "no window: {}", this.status));
        self.with(|this| places.iter().map(|place| this.cut_place(*place)).collect())
    }

    fn glide_cut(&mut self, places: &[[f64; 2]]) {
        let places = self.cut(places);
        self.glide(&places, Modifiers::default());
    }

    /// Drags a file of Fichiers on a point of the panel.
    pub(super) fn drop_file(&mut self, folder: &str, file: &str, name: &str, modifiers: Modifiers) {
        self.with(|this| this.files.open_folder(Path::new(folder)));
        let from = self.file_place(file);
        self.window.draw(self.cx).clear(self.cx);
        let to = self.with(|this| *this.properties.verify_points.get(name).unwrap_or_else(|| panic!("{name} was not drawn")));
        self.glide(&[from, to], modifiers);
    }

    /// The shown animation, how many frames it has, and the chosen ones.
    #[track_caller]
    fn shows_clip(&mut self, name: &str, count: usize, chosen: &[usize]) {
        let shown = self.with(|this| this.sprite_probe());
        assert_eq!(shown, (name.to_owned(), count, chosen.to_vec()), "{}", self.with(|this| this.status.clone()));
    }

    #[track_caller]
    pub(super) fn sprite_lacks(&mut self, line: &str) {
        let text = self.text();
        assert!(!text.contains(line), "{line} should be gone: {text}");
    }

    fn coin(&mut self) -> String {
        self.with(|this| this.document.file_text(FILE)).unwrap()
    }

    fn sprites_step(&mut self, step: usize) -> bool {
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Slime")) {
                    return false;
                }
                self.hit("sprites:open");
            }
            1 => self.hit("sprites:create"),
            2 => {
                self.holds("[sub_resource type=\"SpriteFrames\"");
                self.shows_clip("default", 0, &[]);
                demo::clip("sprite-frames");
                self.hit("sprites:clip:rename");
                test_text("saut", self.window, self.cx);
                test_key("enter", self.window, self.cx);
            }
            3 => {
                self.holds("\"name\": &\"saut\"");
                self.holds("animation = &\"saut\"\n");
                self.drop_file("sprites", "slime.png", "sprites:drop", Modifiers::command());
            }
            4 => {
                if self.with(|this| this.sprites.cutter.is_none()) {
                    return false;
                }
                self.glide_cut(&[[16., 16.], [48., 16.], [80., 16.], [112., 16.], [144., 16.], [176., 16.]]);
                self.hit("cut:add");
            }
            5 => {
                self.shows_clip("saut", 6, &[0, 1, 2, 3, 4, 5]);
                assert_eq!(self.text().matches("type=\"AtlasTexture\"").count(), 6);
                self.holds("region = Rect2(160, 0, 32, 32)\n");
                println!("SPRITES SHEET PASS six frames cut from a sheet dropped with ⌘");
                self.fill("sprites:speed", "12");
            }
            6 => {
                self.holds("\"speed\": 12.0\n");
                self.hit("sprites:play");
                self.with(|this| assert!(this.sprite_playing()));
            }
            7 => {
                let (_, _, chosen) = self.with(|this| this.sprite_probe());
                self.look(80);
                if chosen != [4] {
                    return false;
                }
                test_key("s", self.window, self.cx);
                self.with(|this| assert!(!this.sprite_playing()));
                test_key("shift-d", self.window, self.cx);
                assert_eq!(self.with(|this| (this.sprite_probe().2, this.sprite_playing())), (vec![0], true), "from the start, and no copy");
                test_key("shift-a", self.window, self.cx);
                assert_eq!(self.with(|this| (this.sprite_probe().2, this.sprite_playing())), (vec![5], true), "from the end");
                test_key("s", self.window, self.cx);
                println!("SPRITES PLAY PASS played to its fifth frame, and stopped by S");
                self.hit("sprites:clip:loop");
            }
            8 => {
                self.holds("\"loop\": 2,\n");
                // Two changes at once: the second waits for the first.
                self.hit("sprites:clip:loop");
                self.window.draw(self.cx).clear(self.cx);
                self.hit("sprites:clip:add");
            }
            9 => {
                self.shows_clip("new_animation", 0, &[]);
                self.holds("\"loop\": 0,\n");
                self.hit("sprites:clip:rename");
                test_text("repos", self.window, self.cx);
                test_key("enter", self.window, self.cx);
            }
            10 => {
                self.shows_clip("repos", 0, &[]);
                self.drop_file("sprites", "star.png", "sprites:drop", Modifiers::default());
            }
            11 => {
                self.shows_clip("repos", 1, &[0]);
                self.drop_file("sprites", "slime.png", "sprites:frame:0", Modifiers::command());
            }
            12 => {
                if self.with(|this| this.sprites.cutter.is_none()) {
                    return false;
                }
                self.hit("cut:order:Rows");
                self.hit("cut:turn:0");
                self.glide_cut(&[[16., 48.], [48., 48.]]);
                test_key("enter", self.window, self.cx);
            }
            13 => {
                // From right to left, before the star.
                self.shows_clip("repos", 3, &[0, 1]);
                let (from, to) = self.with(|this| (this.properties.verify_points["sprites:frame:2"], this.properties.verify_points["sprites:frame:0"]));
                self.glide(&[from, to], Modifiers::default());
            }
            14 => {
                self.shows_clip("repos", 3, &[0]);
                self.fill("sprites:duration", "1/4");
            }
            15 => {
                self.holds("\"duration\": 0.25,\n\"texture\": ExtResource(");
                println!("SPRITES FRAMES PASS an image, two parts before it, then a drag and a duration");
                self.hit("sprites:move:right");
            }
            16 => {
                self.shows_clip("repos", 3, &[1]);
                self.hit("sprites:copy");
                self.hit("sprites:paste");
            }
            17 => {
                self.shows_clip("repos", 4, &[3]);
                run_test_input(TestInput::Shortcut("delete"), self.window, self.cx);
            }
            18 => {
                self.shows_clip("repos", 3, &[2]);
                self.with(|this| assert!(this.nodes.iter().any(|row| row.path == "Slime"), "Delete means the frame, not the node"));
                self.with(|this| this.history(false));
            }
            19 => {
                assert_eq!(self.with(|this| this.sprite_probe().1), 4, "undone");
                self.with(|this| this.history(true));
            }
            20 => {
                assert_eq!(self.with(|this| this.sprite_probe().1), 3, "redone");
                self.hit("sprites:clip:saut");
                self.hit("sprites:clip:auto");
            }
            21 => {
                self.holds("autoplay = \"saut\"\n");
                self.hit("sprites:clip:rename");
                test_text("bond", self.window, self.cx);
                test_key("enter", self.window, self.cx);
            }
            22 => {
                self.holds("autoplay = \"bond\"\n");
                self.holds("animation = &\"bond\"\n");
                self.sprite_lacks("saut");
                // Godot locks the frame of a sprite that plays.
                self.with(|this| assert!(this.find_property("frame").is_some_and(|frame| frame.editable), "the sprite stays still in the view"));
                println!("SPRITES CLIPS PASS copied, undone, and renamed with its node");
                self.look(900);
                demo::clip_end();
                self.with(|this| this.select("Coin", false));
            }
            23 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Coin")) {
                    return false;
                }
                self.shows_clip("tourne", 2, &[]);
                self.fill("sprites:speed", "8");
            }
            24 => {
                assert!(self.coin().contains("\"speed\": 8.0\n"), "{}", self.coin());
                self.hit("sprites:clip:rename");
                test_text("brille", self.window, self.cx);
                test_key("enter", self.window, self.cx);
            }
            25 => {
                assert!(self.coin().contains("&\"brille\""));
                self.holds("animation = &\"brille\"\n");
                println!("SPRITES FILE PASS a SpriteFrames in its own file, and the node that shows it");
                assert!(self.with(|this| this.save()) && !self.with(|this| this.document.dirty()));
            }
            _ => unreachable!(),
        }
        true
    }

    fn region_step(&mut self, step: usize) -> bool {
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Gem")) {
                    return false;
                }
                demo::clip("texture-region");
                self.click("region:region_rect");
            }
            // A new region, then its last corner.
            1 => self.glide_cut(&[[66., 2.], [80., 20.], [94., 30.]]),
            2 => {
                self.holds("region_rect = Rect2(66, 2, 28, 28)\n");
                self.glide_cut(&[[94., 30.], [95., 31.], [96., 32.]]);
            }
            3 => {
                self.holds("region_rect = Rect2(66, 2, 30, 30)\n");
                self.with(|this| this.history(false));
            }
            4 => {
                self.holds("region_rect = Rect2(66, 2, 28, 28)\n");
                self.fill("cut:Region(2)", "20 + 4");
            }
            5 => {
                self.holds("region_rect = Rect2(66, 2, 24, 28)\n");
                println!("REGION DRAW PASS drawn, resized, undone and typed");
                self.hit("cut:snap:Slices");
                let gem = self.cut(&[[48., 16.]]);
                run_test_input(TestInput::Click(gem[0]), self.window, self.cx);
            }
            6 => {
                self.holds("region_rect = Rect2(36, 4, 24, 24)\n");
                println!("REGION SLICES PASS a click takes the outline of a drawing");
                self.look(900);
                test_key("escape", self.window, self.cx);
                self.with(|this| {
                    assert!(this.sprites.cutter.is_none());
                    this.select("Board", false);
                });
            }
            7 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Board")) {
                    return false;
                }
                self.click("region:region_rect");
            }
            8 => {
                self.hit("cut:snap:Grid");
                self.glide_cut(&[[3., 35.], [30., 50.], [47., 62.]]);
            }
            9 => {
                self.holds("region_rect = Rect2(0, 32, 48, 32)\n");
                self.hit("cut:snap:Pixels");
                // The lines of the four margins, from the sides of the region.
                self.glide_cut(&[[0., 44.], [4., 44.], [8., 44.]]);
            }
            10 => {
                self.holds("patch_margin_left = 8\n");
                self.fill("cut:Margin(3)", "8");
            }
            11 => {
                self.holds("patch_margin_bottom = 8\n");
                println!("REGION MARGINS PASS one dragged and one typed");
                self.look(900);
                demo::clip_end();
                test_key("enter", self.window, self.cx);
                self.with(|this| this.select("Icon", false));
            }
            12 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Icon")) {
                    return false;
                }
                self.click("res:texture");
            }
            13 => {
                if self.with(|this| this.find_property("texture›region").is_none()) {
                    return false;
                }
                self.click("region:texture›region");
            }
            14 => {
                if self.with(|this| !this.document.text().contains("\nregion = Rect2(98, 2, 28, 28)\n")) {
                    self.glide_cut(&[[98., 2.], [110., 20.], [126., 30.]]);
                    return false;
                }
                println!("REGION ATLAS PASS the region of an AtlasTexture");
                test_key("enter", self.window, self.cx);
                assert!(self.with(|this| this.save()) && !self.with(|this| this.document.dirty()));
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App, region: bool) {
    let entity = entity.clone();
    let steps = if region { REGION } else { SPRITES };
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            while step < steps {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "sprites step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || !this.sprites_settled()
                        })
                        .unwrap();
                    if !waiting {
                        let mut test = Test { entity: &entity, window, cx };
                        if if region { test.region_step(step) } else { test.sprites_step(step) } {
                            step += 1;
                            window.refresh();
                        }
                    }
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
