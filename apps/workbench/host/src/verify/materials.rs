//! The `materials` mode, with real clicks: the parameters of a shader, a new
//! shader made from the inspector, then a gradient and a curve whose points
//! are added, dragged, typed and removed.

use super::previews::{average, dominant};
use crate::properties::shown_point;
use crate::ramps::Ramp;
use crate::script::buffer::Pos;
use crate::{TestInput, Workbench, previews, run_test_input, test_key, test_text};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, Pixels, PlatformInput, Point, WeakEntity, Window};
use std::time::{Duration, Instant};

const MATERIAL: &str = "material_override";
const GRADIENT: &str = "material_override›albedo_texture›gradient";
const CURVE: &str = "material_override›roughness_texture›curve";

pub(super) struct Test<'a> {
    pub(super) entity: &'a WeakEntity<Workbench>,
    pub(super) window: &'a mut Window,
    pub(super) cx: &'a mut App,
}

impl Test<'_> {
    pub(super) fn with<R>(&mut self, read: impl FnOnce(&mut Workbench) -> R) -> R {
        self.entity.update(self.cx, |this, _| read(this)).unwrap()
    }

    pub(super) fn click(&mut self, name: &str) {
        let at = shown_point(self.entity, name, self.window, self.cx);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    pub(super) fn enter(&mut self, name: &str, text: &str) {
        self.click(name);
        test_text(text, self.window, self.cx);
        test_key("enter", self.window, self.cx);
        self.edits(name);
    }

    /// Whether the last gesture asked Godot for an edit.
    pub(super) fn edits(&mut self, what: &str) {
        self.with(|this| assert!(this.properties.pending_edit.is_some(), "{what} sent no edit: {}", this.status));
    }

    /// Opens the class of `material_override`, then the material.
    pub(super) fn open_material(&mut self) {
        self.click("group:GeometryInstance3D");
        self.click(&format!("res:{MATERIAL}"));
    }

    /// Fills an empty slot from its list of classes.
    pub(super) fn create(&mut self, name: &str, class: &str) {
        self.click(&format!("prop:{name}"));
        self.click(&format!("new:{name}:{class}"));
        self.edits(name);
    }

    /// The pixel of an offset and a value of a ramp, once the ramp is in view.
    pub(super) fn ramp_at(&mut self, name: &str, below: &str, at: (f64, f64)) -> Point<Pixels> {
        shown_point(self.entity, below, self.window, self.cx);
        self.with(|this| this.ramp_at(name, at))
    }

    pub(super) fn drag(&mut self, start: Point<Pixels>, end: Point<Pixels>, cancel: bool) {
        run_test_input(TestInput::Drag { start, end, cancel, snap: false }, self.window, self.cx);
    }

    pub(super) fn right_click(&mut self, position: Point<Pixels>) {
        let event = MouseDownEvent { button: MouseButton::Right, position, modifiers: Modifiers::default(), click_count: 1, ..Default::default() };
        self.window.dispatch_event(PlatformInput::MouseDown(event), self.cx);
    }

    pub(super) fn text(&mut self) -> String {
        self.with(|this| this.document.text().to_owned())
    }

    pub(super) fn holds(&mut self, line: &str) {
        let text = self.text();
        assert!(text.contains(line), "{line} is missing: {text}");
    }

    pub(super) fn offsets(&mut self, name: &str) -> Vec<f64> {
        self.with(|this| match this.find_property(name).and_then(|property| property.ramp.clone()).expect("a ramp") {
            Ramp::Gradient { points, .. } => points.iter().map(|point| point[0]).collect(),
            Ramp::Curve { points, .. } => points.iter().map(|point| point[0]).collect(),
        })
    }

    /// Runs one step. False when it has to wait.
    fn step(&mut self, step: usize) -> bool {
        let parameter = |name: &str| format!("{MATERIAL}›shader_parameter/{name}");
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Box")) {
                    return false;
                }
                self.open_material();
            }
            1 => {
                self.with(|this| {
                    let value = |name: &str| this.find_property(&parameter(name)).unwrap_or_else(|| panic!("{name} is not listed")).clone();
                    assert_eq!((value("tint").kind.as_str(), value("tint").display().as_str()), ("color", "#FF0000"));
                    assert_eq!((value("strength").display(), value("weights").display()), ("1".into(), "1 ; 1 ; 1 ; 1".into()));
                    assert_eq!(value("mode").display(), "B", "a hint_enum lists its names");
                    assert!(value("pattern").droppable && !value("pattern").choices.is_empty(), "a sampler takes a texture");
                });
                self.enter(&format!("prop:{}", parameter("tint")), "#0000FF");
            }
            2 => {
                let key = previews::node_key("Box", MATERIAL);
                if self.with(|this| !this.previews.is_fresh(&key)) {
                    return false;
                }
                self.holds("shader_parameter/tint = Color(0, 0, 1, 1)");
                let (color, _) = self.with(|this| average(this.previews.png(&key).expect("the material's picture")));
                assert!(dominant(color, 2), "the shader takes the new color: {color:?}");
                self.with(|this| this.history(false));
            }
            3 => {
                self.with(|this| assert!(!this.document.dirty(), "undone"));
                self.with(|this| this.history(true));
            }
            4 => self.enter(&format!("prop:{}:3", parameter("weights")), "0,5"),
            5 => {
                self.holds("shader_parameter/weights = Vector4(1, 1, 1, 0.5)");
                println!("MATERIALS PARAMETERS PASS a color and a Vector4 of the shader, undone and redone");
                self.click(&format!("edit:{MATERIAL}›shader"));
                self.with(|this| {
                    let open = this.script.open.as_mut().expect("the shader opens in the Script panel");
                    assert_eq!(open.resource, "res://materials/tint.gdshader");
                    open.buffer.select(Pos::new(2, 0), Pos::new(2, 0));
                    open.buffer.insert("uniform float extra = 0.25;\n");
                    assert!(this.save_script());
                });
            }
            6 => {
                if self.with(|this| this.find_property(&parameter("extra")).is_none()) {
                    return false;
                }
                self.with(|this| assert_eq!(this.find_property(&parameter("extra")).unwrap().display(), "0.25", "the shader's default"));
                self.enter(&format!("prop:{}", parameter("extra")), "0,75");
            }
            7 => {
                // The scene did not have this line: it goes where Godot writes it.
                self.holds("shader = ExtResource(\"1_tint\")\nshader_parameter/extra = 0.75\nshader_parameter/tint");
                println!("MATERIALS SHADER PASS a saved uniform shows in the inspector and takes a value");
                self.with(|this| this.select("Plain", false));
            }
            8 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Plain")) {
                    return false;
                }
                self.open_material();
            }
            9 => {
                self.click(&format!("prop:{MATERIAL}›shader"));
                let name = self.with(|this| this.number_input.as_ref().map(|input| input.text.clone()));
                assert_eq!(name.as_deref(), Some("materials/plain.gdshader"), "a name after the node");
                test_key("enter", self.window, self.cx);
                self.edits("Nouveau shader…");
            }
            10 => {
                self.holds("[ext_resource type=\"Shader\" path=\"res://materials/plain.gdshader\"");
                self.with(|this| {
                    let open = this.script.open.as_ref().expect("the new shader opens");
                    assert_eq!(open.resource, "res://materials/plain.gdshader");
                    assert_eq!(open.buffer.line(0), "shader_type spatial;");
                    assert!(this.files.absolute(std::path::Path::new("materials/plain.gdshader")).is_ok());
                    println!("MATERIALS NEW SHADER PASS plain.gdshader is in the project and in the material");
                    this.select("Ramp", false);
                });
            }
            11 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Ramp")) {
                    return false;
                }
                self.open_material();
            }
            12 => self.create(&format!("{MATERIAL}›albedo_texture"), "GradientTexture1D"),
            13 => self.create(GRADIENT, "Gradient"),
            14 => {
                assert_eq!(self.offsets(GRADIENT), [0., 1.]);
                // Pressing between the points adds one, and it follows the pointer.
                let below = format!("reverse:{GRADIENT}");
                let (start, end) = (self.ramp_at(GRADIENT, &below, (0.5, 0.)), self.ramp_at(GRADIENT, &below, (0.3, 0.)));
                self.drag(start, end, false);
                self.edits("the new point");
            }
            15 => {
                let offsets = self.offsets(GRADIENT);
                assert!(offsets.len() == 3 && (offsets[1] - 0.3).abs() < 0.01, "{offsets:?}");
                self.enter(&format!("prop:{GRADIENT}›point_1/offset"), "0,25");
            }
            16 => {
                self.holds("offsets = PackedFloat32Array(0, 0.25, 1)\n");
                self.enter(&format!("prop:{GRADIENT}›point_1/color"), "#FF0000");
            }
            17 => {
                self.holds("colors = PackedColorArray(0, 0, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1)\n");
                let below = format!("reverse:{GRADIENT}");
                let (start, end) = (self.ramp_at(GRADIENT, &below, (0.25, 0.)), self.ramp_at(GRADIENT, &below, (0.8, 0.)));
                self.drag(start, end, true);
                self.with(|this| assert!(this.properties.pending_edit.is_none(), "Escape drops the drag"));
                let start = self.ramp_at(GRADIENT, &below, (1., 0.));
                self.right_click(start);
                self.edits("the right click");
            }
            18 => {
                assert_eq!(self.offsets(GRADIENT), [0., 0.25]);
                self.with(|this| this.history(false));
            }
            19 => {
                assert_eq!(self.offsets(GRADIENT), [0., 0.25, 1.]);
                println!("MATERIALS GRADIENT PASS a point added, dragged, typed, colored and removed");
                // Closed, the gradient leaves room for the curve.
                self.click(&format!("res:{MATERIAL}›albedo_texture"));
                self.create(&format!("{MATERIAL}›roughness_texture"), "CurveTexture");
            }
            20 => self.create(CURVE, "Curve"),
            21 => {
                assert!(self.offsets(CURVE).is_empty());
                self.click(&format!("preset:{CURVE}:1"));
                self.edits("the preset");
            }
            22 => {
                self.holds("_data = [Vector2(0, 0), 0.0, 1.0, 0, 1, Vector2(1, 1), 1.0, 0.0, 1, 0]\npoint_count = 2\n");
                let below = format!("preset:{CURVE}:1");
                let (start, end) = (self.ramp_at(CURVE, &below, (0.4, 0.2)), self.ramp_at(CURVE, &below, (0.6, 0.8)));
                self.drag(start, end, false);
                self.edits("the new point");
            }
            23 => {
                assert_eq!(self.offsets(CURVE).len(), 3);
                self.enter(&format!("prop:{CURVE}›point_1/position:0"), "0,5");
            }
            24 => self.enter(&format!("prop:{CURVE}›point_1/position:1"), "0,75"),
            25 => {
                // The ends are linear: Godot turns them towards the new point.
                self.holds("_data = [Vector2(0, 0), 0.0, 1.5, 0, 1, Vector2(0.5, 0.75), 0.0, 0.0, 0, 0, Vector2(1, 1), 0.5, 0.0, 1, 0]\npoint_count = 3\n");
                self.enter(&format!("prop:{CURVE}›max_value"), "2");
            }
            26 => {
                self.holds("_limits = [0.0, 2.0, 0.0, 1.0]\n_data = ");
                println!("MATERIALS CURVE PASS a preset, a point added and typed, and the highest value");
                assert!(self.with(|this| this.save()));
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
        while step < 27 {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            cx.update(|window, cx| {
                let waiting = entity
                    .update(cx, |this, _| {
                        assert!(start.elapsed() < crate::verify::patience(60), "materials step {step}: {}", this.status);
                        this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some()
                    })
                    .unwrap();
                if !waiting && (Test { entity: &entity, window, cx }).step(step) {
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
