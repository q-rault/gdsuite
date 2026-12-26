//! The `sliders` mode, with real drags: a number on its slider and without one,
//! the color picker, a gradient, each shown on the live scene before the edit,
//! then the values put back to their defaults.

use super::materials::Test;
use crate::value_drag::Part;
use crate::{TestInput, Workbench, run_test_input, test_key};
use gpui::{App, Pixels, Point, WeakEntity, Window, point, px};
use std::time::{Duration, Instant};

const MATERIAL: &str = "material_override";
const GRADIENT: &str = "material_override›albedo_texture›gradient";
const RED: usize = 0;
const BLUE: usize = 2;

impl Test<'_> {
    /// Where a drag of a number starts, and how wide its field is.
    fn field(&mut self, name: &str, component: usize) -> (Point<Pixels>, Pixels) {
        let shown = self.with(|this| this.find_property(name).is_some_and(|property| property.value.is_array()));
        let point_name = if shown { format!("prop:{name}:{component}") } else { format!("prop:{name}") };
        let at = crate::properties::shown_point(self.entity, &point_name, self.window, self.cx);
        (at, self.with(|this| this.field_width(name, component)))
    }

    fn picker(&mut self, part: Part, at: (f32, f32)) -> Point<Pixels> {
        crate::properties::shown_point(self.entity, &format!("picker:{part:?}"), self.window, self.cx);
        self.with(|this| this.picker_at(part, at))
    }

    /// Presses and moves, without releasing the button.
    fn hold(&mut self, start: Point<Pixels>, end: Point<Pixels>) {
        run_test_input(TestInput::BoxPreview { start, end }, self.window, self.cx);
    }

    fn probe(&mut self) {
        self.with(|this| {
            this.pixels = None;
            // Next to the center, where the gizmo of the selected node is.
            this.send("pixel_probe 0.46 0.54");
        });
    }

    /// Whether the box now shows mostly this channel. None while Godot draws.
    fn shows(&mut self, channel: usize, what: &str) -> Option<()> {
        let color = self.with(|this| this.pixels)?;
        let others = [0, 1, 2].into_iter().filter(|other| *other != channel).map(|other| color[other]).fold(0., f32::max);
        // The selection tints the box: its blue shows as a purple.
        assert!(color[channel] > others + 0.1, "{what}: {color:?}");
        Some(())
    }

    fn slide(&mut self, step: usize, original: &mut String) -> bool {
        let parameter = |name: &str| format!("{MATERIAL}›shader_parameter/{name}");
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Box")) {
                    return false;
                }
                *original = self.text();
                self.with(|this| this.send("frame"));
                self.open_material();
            }
            1 => {
                let (at, width) = self.field(&parameter("strength"), 0);
                self.drag(at, at + point(width * 0.25, px(0.)), false);
                self.edits("the slider");
            }
            2 => {
                self.holds("shader_parameter/strength = 1.5\n");
                // Without bounds, a hundredth per pixel.
                let (at, _) = self.field(&parameter("weights"), 1);
                self.drag(at, at + point(px(50.), px(0.)), false);
                self.edits("the free number");
            }
            3 => {
                self.holds("shader_parameter/weights = Vector4(1, 1.5, 1, 1)\n");
                self.enter(&format!("prop:{}", parameter("strength")), "9");
            }
            4 => {
                self.holds("shader_parameter/strength = 2.0\n");
                println!("SLIDERS NUMBERS PASS a slider, a number without bounds, and a typed value kept in its bounds");
                self.click(&format!("revert:{}", parameter("strength")));
                self.edits("the default");
            }
            5 => {
                self.holds("shader_parameter/strength = 1.0\n");
                self.with(|this| assert!(this.find_property(&parameter("strength")).unwrap().revert.is_none(), "already the default"));
                self.click(&format!("revert:{}", parameter("weights")));
                self.edits("the default of a vector");
            }
            6 => {
                assert_eq!(self.text(), *original, "both parameters are back");
                self.probe();
            }
            7 => {
                if self.shows(RED, "before the picker").is_none() {
                    return false;
                }
                self.click(&format!("swatch:{}", parameter("tint")));
                let (start, end) = (self.picker(Part::Hue, (0.1, 0.5)), self.picker(Part::Hue, (0.667, 0.5)));
                self.hold(start, end);
                self.with(|this| assert!(this.values.shown(&parameter("tint")).is_some(), "the picker shows the new hue"));
                self.probe();
            }
            8 => {
                if self.shows(BLUE, "during the drag").is_none() {
                    return false;
                }
                assert_eq!(self.text(), *original, "the scene waits for the button");
                test_key("escape", self.window, self.cx);
                self.probe();
            }
            9 => {
                if self.shows(RED, "after Escape").is_none() {
                    return false;
                }
                assert_eq!(self.text(), *original);
                println!("SLIDERS LIVE PASS the box follows the picker, and Escape gives its color back");
                let (start, end) = (self.picker(Part::Hue, (0.1, 0.5)), self.picker(Part::Hue, (0.667, 0.5)));
                self.drag(start, end, false);
                self.edits("the hue");
            }
            10 => {
                let (start, end) = (self.picker(Part::Shades, (0.9, 0.1)), self.picker(Part::Shades, (0.5, 0.25)));
                self.drag(start, end, false);
                self.edits("the shade");
            }
            11 => {
                let (start, end) = (self.picker(Part::Alpha, (0.9, 0.5)), self.picker(Part::Alpha, (0.5, 0.5)));
                self.drag(start, end, false);
                self.edits("the alpha");
            }
            12 => {
                let color = self.with(|this| this.find_property(&parameter("tint")).unwrap().components());
                let close = color.iter().zip([0.375, 0.375, 0.75, 0.5]).all(|(value, wanted)| (value - wanted).abs() < 0.02);
                assert!(close, "{color:?}");
                self.enter(&format!("prop:{}", parameter("tint")), "#00FF0080");
            }
            13 => {
                self.holds("shader_parameter/tint = Color(0, 1, 0, 0.5019608)\n");
                println!("SLIDERS COLOR PASS the hue, the shade and the alpha picked, then typed");
                self.click(&format!("revert:{}", parameter("tint")));
                self.edits("the default color");
            }
            14 => {
                assert_eq!(self.text(), *original, "the color is back");
                self.with(|this| this.select("Ramp", false));
            }
            15 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Ramp")) {
                    return false;
                }
                self.with(|this| this.send("frame"));
                self.open_material();
            }
            16 => self.click(&format!("res:{MATERIAL}›albedo_texture")),
            17 => self.click(&format!("res:{GRADIENT}")),
            18 => {
                let below = format!("reverse:{GRADIENT}");
                let (start, end) = (self.ramp_at(GRADIENT, &below, (1., 0.)), self.ramp_at(GRADIENT, &below, (0.02, 0.)));
                self.hold(start, end);
                self.probe();
            }
            19 => {
                if self.shows(BLUE, "while the point moves").is_none() {
                    return false;
                }
                assert_eq!(self.text(), *original);
                test_key("escape", self.window, self.cx);
                self.probe();
            }
            20 => {
                if self.shows(RED, "the point is back").is_none() {
                    return false;
                }
                println!("SLIDERS GRADIENT PASS the box follows a dragged point");
                self.with(|this| this.select("Script", false));
            }
            21 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Script")) {
                    return false;
                }
                // One step of ten is a tenth of the field.
                let (at, width) = self.field("count", 0);
                self.drag(at, at + point(width * 0.2, px(0.)), false);
                self.edits("the script's variable");
            }
            22 => {
                self.holds("count = 7\n");
                self.click("revert:count");
                self.edits("the script's default");
            }
            23 => {
                let text = self.text();
                assert!(!text.contains("count = "), "Godot leaves the default out: {text}");
                self.click("revert:tags");
                self.edits("the array's default");
            }
            24 => {
                let text = self.text();
                assert!(!text.contains("tags = "), "{text}");
                self.with(|this| this.history(false));
            }
            25 => self.with(|this| this.history(false)),
            26 => self.with(|this| this.history(false)),
            27 => {
                assert_eq!(self.text(), *original, "undone");
                println!("SLIDERS DEFAULTS PASS a variable and an array of a script, undone");
            }
            28 => self.enter("prop:count", "(1+2)*2"),
            29 => {
                self.holds("count = 6\n");
                self.enter("prop:angle", "90/2");
            }
            30 => {
                self.holds("angle = 0.785398");
                self.with(|this| assert_eq!(this.find_property("angle").unwrap().display(), "45°"));
                self.click("prop:angle");
                test_key("enter", self.window, self.cx);
                self.with(|this| {
                    assert!(this.number_input.is_none() && this.properties.pending_edit.is_none(), "an untouched field changes nothing");
                    this.history(false);
                });
            }
            31 => self.with(|this| this.history(false)),
            32 => {
                assert_eq!(self.text(), *original, "undone");
                println!("SLIDERS MATH PASS a calculation, and an angle typed in degrees and saved in radians");
                self.entity.update(self.cx, |this, cx| {
                    this.select("Player", false);
                    this.reveal_panel(crate::layout::Panel::Animation, cx);
                }).unwrap();
            }
            33 => {
                if self.with(|this| this.animation.current().is_none_or(|(player, _)| player.path != "Player")) {
                    return false;
                }
                self.with(|this| {
                    this.animation.show_track(0);
                    this.animation.selected = vec![(0, 0)];
                    this.request_key();
                });
            }
            34 => {
                if self.with(|this| this.animation.key.is_none()) {
                    return false;
                }
                self.with(|this| {
                    let key = this.animation.key.clone().unwrap();
                    assert!(key.value_kind == "degrees" && (key.values[1] - 90.).abs() < 1e-3, "{key:?}");
                });
                self.window.draw(self.cx).clear(self.cx);
                let at = self.with(|this| this.animation.verify_points["keyfield:1"]);
                run_test_input(TestInput::Click(at), self.window, self.cx);
                crate::test_text("180/4", self.window, self.cx);
                test_key("enter", self.window, self.cx);
                self.with(|this| assert!(this.animation.pending_keys.is_some(), "the key sent no edit: {}", this.status));
            }
            35 => {
                self.holds("Vector3(0, 0.785398");
                self.with(|this| this.history(false));
            }
            36 => {
                assert_eq!(self.text(), *original, "undone");
                println!("SLIDERS ANGLES PASS a key of a rotation, in degrees");
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window.spawn(cx, async move |cx| {
        let start = Instant::now();
        let mut step = 0;
        let mut original = String::new();
        while step < 37 {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            cx.update(|window, cx| {
                let waiting = entity
                    .update(cx, |this, _| {
                        assert!(start.elapsed() < crate::verify::patience(60), "sliders step {step}: {}", this.status);
                        this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some()
                    })
                    .unwrap();
                if !waiting && (Test { entity: &entity, window, cx }).slide(step, &mut original) {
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
