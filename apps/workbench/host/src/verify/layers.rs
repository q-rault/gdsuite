//! The `layers` mode, with real clicks: the cells of a collision layer and
//! mask, several painted in one drag, a layer alone, then the names of the
//! project, given and used from the inspector.

use super::materials::Test;
use crate::layout::Panel;
use crate::properties::shown_point;
use crate::{Workbench, demo, test_key, test_text};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, WeakEntity, Window};
use std::time::{Duration, Instant};

const LAYER: &str = "collision_layer";
const MASK: &str = "collision_mask";
const STEPS: usize = 14;

impl Test<'_> {
    fn picture(&mut self) {
        if demo::recording() {
            self.window.draw(self.cx).clear(self.cx);
            demo::frame(self.window, 900, None);
        }
    }

    fn solo(&mut self, name: &str) {
        let position = shown_point(self.entity, name, self.window, self.cx);
        let modifiers = Modifiers { platform: true, ..Default::default() };
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, ..Default::default() }), self.cx);
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 }), self.cx);
        self.edits(name);
    }

    /// Presses the first cell and crosses the others, without releasing the button.
    fn cross(&mut self, property: &str, cells: &[usize]) {
        for (index, cell) in cells.iter().enumerate() {
            let position = shown_point(self.entity, &format!("layer:{property}:{cell}"), self.window, self.cx);
            let event = if index == 0 {
                PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() })
            } else {
                PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() })
            };
            self.window.dispatch_event(event, self.cx);
            self.picture();
        }
    }

    fn release(&mut self, property: &str, cell: usize) {
        let position = shown_point(self.entity, &format!("layer:{property}:{cell}"), self.window, self.cx);
        let event = MouseUpEvent { button: MouseButton::Left, position, modifiers: Modifiers::default(), click_count: 1 };
        self.window.dispatch_event(PlatformInput::MouseUp(event), self.cx);
    }

    fn rename(&mut self, property: &str, cell: usize, name: &str) {
        let at = shown_point(self.entity, &format!("layer:{property}:{cell}"), self.window, self.cx);
        self.right_click(at);
        if name.is_empty() {
            test_key("backspace", self.window, self.cx);
        } else {
            test_text(name, self.window, self.cx);
        }
        self.picture();
        test_key("enter", self.window, self.cx);
        self.edits("the name of a layer");
    }

    fn project_text(&mut self) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join("project.godot")).unwrap())
    }

    fn layer(&mut self, step: usize, original: &mut String) -> bool {
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Wall")) {
                    return false;
                }
                *original = self.text();
                self.with(|this| this.properties.open.insert("CollisionObject3D›Collision".into()));
                demo::clip("layer-names");
                self.click(&format!("layer:{LAYER}:3"));
                self.edits("a cell");
            }
            1 => {
                self.holds("collision_layer = 5\n");
                self.cross(MASK, &[2, 3, 4]);
                let before = self.text();
                assert!(!before.contains("collision_mask"), "the scene waits for the button: {before}");
                self.release(MASK, 4);
                self.edits("the cells crossed");
            }
            2 => {
                self.holds("collision_mask = 15\n");
                self.with(|this| this.history(false));
            }
            3 => {
                self.holds("collision_layer = 5\n");
                let text = self.text();
                assert!(!text.contains("collision_mask"), "one undo for the whole drag: {text}");
                println!("LAYERS CELLS PASS a click and a drag, one edit each");
                self.cross(MASK, &[2, 3]);
                test_key("escape", self.window, self.cx);
                self.with(|this| assert!(this.properties.pending_edit.is_none() && this.find_property(MASK).unwrap().number() == Some(1.), "Escape"));
                self.solo(&format!("layer:{LAYER}:2"));
            }
            4 => {
                self.holds("collision_layer = 2\n");
                self.solo(&format!("layer:{LAYER}:2"));
            }
            5 => {
                self.holds("collision_layer = 4294967293\n");
                println!("LAYERS ALONE PASS Command keeps one layer, then all the others");
                self.rename(MASK, 2, "Ennemis");
            }
            6 => {
                let text = self.project_text();
                assert!(text.contains("[layer_names]\n") && text.contains("3d_physics/layer_2=\"Ennemis\"\n"), "{text}");
                println!("LAYERS NAME PASS a right click names a layer in project.godot");
                self.click(&format!("layers-list:{MASK}"));
                self.click(&format!("layer-named:{MASK}:2"));
                self.edits("the list");
            }
            7 => {
                self.holds("collision_mask = 3\n");
                self.picture();
                println!("LAYERS LIST PASS the named layer turns on from the list");
                self.click(&format!("layers-list:{MASK}"));
                self.click(&format!("layers-more:{MASK}"));
                self.click(&format!("layer:{MASK}:32"));
                self.edits("the last cell");
            }
            8 => {
                self.holds("collision_mask = 2147483651\n");
                self.picture();
                demo::clip_end();
                println!("LAYERS MORE PASS the arrow shows the 32 layers");
                self.rename(MASK, 2, "");
            }
            9 => {
                let text = self.project_text();
                assert!(!text.contains("Ennemis"), "{text}");
                self.with(|this| this.select("Box", false));
            }
            10 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Box")) {
                    return false;
                }
                self.click("layers-more:layers");
                self.window.draw(self.cx).clear(self.cx);
                self.with(|this| assert!(!this.properties.verify_points.contains_key("layer:layers:21"), "20 layers to draw"));
                self.click("layer:layers:20");
                self.edits("a render layer");
            }
            11 => {
                self.holds("layers = 524289\n");
                self.click("layers-list:layers");
                self.click("layers-names:layers");
            }
            12 => {
                let listed = self.with(|this| this.panel_shown(Panel::Project) && this.find_property("setting:layer_names/3d_render/layer_1").is_some());
                if !listed {
                    return false;
                }
                self.window.draw(self.cx).clear(self.cx);
                self.with(|this| assert!(this.properties.verify_points.contains_key("prop:setting:layer_names/3d_render/layer_1"), "their page of Projet"));
                println!("LAYERS RENDER PASS twenty layers to draw, and their names in Projet");
                self.with(|this| this.project.leave());
            }
            13 => {
                if self.with(|this| this.document.dirty()) {
                    self.with(|this| this.history(false));
                    return false;
                }
                assert_eq!(self.text(), *original, "undone");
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
            let mut original = String::new();
            while step < STEPS {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "layers step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || this.project.waiting()
                        })
                        .unwrap();
                    if !waiting && (Test { entity: &entity, window, cx }).layer(step, &mut original) {
                        step += 1;
                        window.refresh();
                    }
                })
                .unwrap();
            }
            println!("LAYERS PASS");
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
