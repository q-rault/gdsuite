//! The `new-resource` mode, with real clicks: a resource made in an empty slot
//! that accepts many classes, from its list or from the filter over it.

use super::materials::Test;
use crate::inspector::InputTarget;
use crate::{Workbench, test_key, test_text};
use gpui::{App, WeakEntity, Window};
use std::time::Instant;

const TEXTURE: &str = "environment›adjustment_color_correction";
/// What the menu of Godot 4.8 offers for these slots, in its order.
const MESHES: &str = "BoxMesh SphereMesh CapsuleMesh CylinderMesh PrismMesh TorusMesh PlaneMesh QuadMesh TextMesh RibbonTrailMesh TubeTrailMesh PointMesh ArrayMesh ImmediateMesh PlaceholderMesh";
/// Without the textures that only an import or code fills. The hint of the light leaves seven others out.
const PROJECTORS: &str = "StreamedTexture2D CurveTexture CurveXYZTexture GradientTexture1D GradientTexture2D DrawableTexture2D DPITexture NoiseTexture2D";

impl Test<'_> {
    fn choices(&mut self, name: &str) -> String {
        self.with(|this| this.find_property(name).unwrap_or_else(|| panic!("{name} is not listed")).choices.join(" "))
    }

    /// Opens the classes of a slot: the keys go to the filter.
    fn list(&mut self, name: &str) {
        self.click(&format!("prop:{name}"));
        self.with(|this| {
            assert_eq!(this.properties.choosing.as_deref(), Some(name), "Nouveau did not list the classes");
            assert!(this.number_input.as_ref().is_some_and(|input| input.target == InputTarget::ClassFilter), "the filter did not take the keys");
        });
    }

    fn empty(&mut self, name: &str) {
        self.with(|this| {
            assert!(!this.document.dirty(), "the scene is the saved one: {}", this.document.text());
            assert_eq!(this.find_property(name).unwrap().display(), "Vide");
        });
    }

    fn listed(&mut self, node: &str) -> bool {
        self.with(|this| this.properties.path.as_deref() == Some(node))
    }

    /// Runs one step. False when it has to wait.
    fn new_resource_step(&mut self, step: usize) -> bool {
        match step {
            0 => {
                if !self.listed("Box") {
                    return false;
                }
                assert_eq!(self.choices("mesh"), MESHES);
                self.list("mesh");
                test_text("zzz", self.window, self.cx);
                self.with(|this| assert!(this.shown_classes("mesh").is_empty()));
                test_key("enter", self.window, self.cx);
                self.with(|this| {
                    assert_eq!(this.status, "Rien ne correspond.");
                    assert!(this.properties.pending_edit.is_none() && this.properties.choosing.is_some(), "the list stays open");
                });
                test_key("escape", self.window, self.cx);
                self.with(|this| assert!(this.properties.choosing.is_none() && this.number_input.is_none(), "Échap closes the list"));
                self.empty("mesh");
                println!("NEW RESOURCE LIST PASS the classes of Godot in its order, and Échap creates nothing");
            }
            1 => {
                self.list("mesh");
                test_text("b mesh", self.window, self.cx);
                self.with(|this| assert_eq!(this.shown_classes("mesh"), ["BoxMesh", "RibbonTrailMesh", "TubeTrailMesh"]));
                self.click("new:mesh:BoxMesh");
                self.edits("the click on BoxMesh");
                self.with(|this| assert!(this.properties.choosing.is_none() && this.number_input.is_none(), "the choice closes the list"));
            }
            2 => {
                self.holds("[sub_resource type=\"BoxMesh\" id=");
                self.holds("mesh = SubResource(\"BoxMesh_");
                self.with(|this| {
                    let mesh = this.find_property("mesh").unwrap();
                    assert!(mesh.embedded && mesh.text == "BoxMesh" && !mesh.children.is_empty(), "the new mesh opens: {mesh:?}");
                    this.history(false);
                });
            }
            3 => {
                self.empty("mesh");
                self.with(|this| this.history(true));
            }
            4 => {
                self.holds("mesh = SubResource(\"BoxMesh_");
                println!("NEW RESOURCE MESH PASS a BoxMesh created, undone and redone");
                self.with(|this| this.select("Camera", false));
            }
            5 => {
                if !self.listed("Camera") {
                    return false;
                }
                self.click("res:environment");
            }
            6 => {
                if self.with(|this| this.find_property(TEXTURE).is_none()) {
                    return false;
                }
                let choices = self.choices(TEXTURE);
                assert!(choices.split(' ').count() > 16 && choices.starts_with("ViewportTexture ") && choices.ends_with(" NoiseTexture3D"), "{choices}");
                self.list(TEXTURE);
                // Without the mouse: Entrée takes the first class left.
                test_text("noise 3d", self.window, self.cx);
                test_key("enter", self.window, self.cx);
                self.edits("Entrée");
            }
            7 => {
                self.holds("adjustment_color_correction = SubResource(\"NoiseTexture3D_");
                self.with(|this| this.history(false));
            }
            8 => {
                assert!(!self.text().contains("NoiseTexture3D"), "undone");
                self.with(|this| this.history(true));
            }
            9 => {
                self.holds("adjustment_color_correction = SubResource(\"NoiseTexture3D_");
                println!("NEW RESOURCE TEXTURE PASS a NoiseTexture3D created from the keyboard, undone and redone");
                self.with(|this| this.select("Light", false));
            }
            10 => {
                if !self.listed("Light") {
                    return false;
                }
                assert_eq!(self.choices("light_projector"), PROJECTORS);
                println!("NEW RESOURCE EXCLUDED PASS a light does not offer the textures its hint leaves out");
                self.with(|this| this.select("Holder", false));
            }
            11 => {
                if !self.listed("Holder") {
                    return false;
                }
                // Any resource at all: the list stops, and the filter finds the others.
                assert!(self.choices("anything").split(' ').count() > 300);
                self.list("anything");
                self.with(|this| assert_eq!(this.shown_classes("anything").len(), crate::animation::calls::LISTED));
                test_text("box mesh", self.window, self.cx);
                test_key("enter", self.window, self.cx);
                self.edits("Entrée");
            }
            12 => {
                self.holds("anything = SubResource(\"BoxMesh_");
                self.enter("prop:anything›size:0", "2");
            }
            13 => {
                self.holds("size = Vector3(2, 1, 1)");
                println!("NEW RESOURCE SCRIPT PASS a variable of a script takes a BoxMesh, whose size changes");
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
        while step < 14 {
            super::turn(&entity, cx, 50).await;
            cx.update(|window, cx| {
                let waiting = entity
                    .update(cx, |this, _| {
                        assert!(start.elapsed() < crate::verify::patience(60), "new-resource step {step}: {}", this.status);
                        this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some()
                    })
                    .unwrap();
                if !waiting && (Test { entity: &entity, window, cx }).new_resource_step(step) {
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
