//! The end-of-L2 test: build a small 3D level with the interface alone, save
//! it, and let Godot check it. A cube from the palette gets a new red
//! material, a coin comes from Fichiers, its property is overridden and it
//! moves in the inspector.

use crate::{NodeKind, TestInput, Workbench, properties::NodeProperty};

impl Workbench {
    fn level_property(&self, name: &str) -> NodeProperty {
        fn search<'a>(properties: &'a [NodeProperty], name: &str) -> Option<&'a NodeProperty> {
            properties.iter().find_map(|property| (property.name == name).then_some(property).or_else(|| search(&property.children, name)))
        }
        self.properties
            .groups
            .iter()
            .find_map(|group| search(&group.properties, name))
            .cloned()
            .unwrap_or_else(|| panic!("{name} is not listed"))
    }

    /// Each scene reload of the level test: Godot lists the selection next.
    pub(super) fn verify_level_reload(&mut self) -> Option<TestInput> {
        let step = self.test.step;
        self.test.step += 1;
        match step {
            2..=6 => {
                self.test.props_next = Some(step as u8 - 1);
                None
            }
            step => panic!("unexpected level reload at step {step}"),
        }
    }

    /// Godot listed the selected node's properties during the level test.
    pub(super) fn verify_level_listed(&mut self, stage: u8) -> Option<TestInput> {
        match stage {
            1 => {
                assert_eq!(self.selected_paths.as_slice(), ["Cube"], "the placed cube is selected");
                let material = self.level_property("material_override");
                assert!(material.editable && !material.embedded, "{material:?}");
                println!("LEVEL CUBE PASS placed from the palette");
                Some(TestInput::Properties("material-new"))
            }
            2 => Some(TestInput::Properties("albedo")),
            3 => {
                assert_eq!(self.level_property("material_override›albedo_color").components(), [1., 0., 0., 1.]);
                println!("LEVEL MATERIAL PASS a new red material on the cube");
                Some(TestInput::Properties("instance-drop"))
            }
            4 => {
                assert_eq!(self.selected_paths.as_slice(), ["Coin"], "the coin instance is selected");
                println!("LEVEL INSTANCE PASS coin.tscn dropped from Fichiers");
                Some(TestInput::Properties("pickable-on"))
            }
            5 => {
                assert_eq!(self.level_property("input_ray_pickable").value, serde_json::json!(true));
                println!("LEVEL OVERRIDE PASS input_ray_pickable overridden on the coin");
                Some(TestInput::Level("coin-x"))
            }
            stage => panic!("unexpected level stage {stage}"),
        }
    }

    /// The coin moved: save the level.
    pub(super) fn verify_level_moved(&mut self) {
        let pose = self.pose.expect("the coin pose");
        assert!((pose.position[0] - 24.).abs() < 1e-4, "{pose:?}");
        println!("LEVEL MOVE PASS the coin is at x = 24");
        self.save();
        assert!(!self.document.dirty(), "{}", self.status);
        println!("LEVEL PASS");
        self.test.step = 8;
    }
}

/// The level test's own clicks: the palette cube, and the coin's X field.
pub(super) fn verify_step(step: &str, entity: &gpui::WeakEntity<Workbench>, window: &mut gpui::Window, cx: &mut gpui::App) {
    use crate::run_test_input;
    match step {
        "cube" => {
            entity.update(cx, |this, cx| this.toggle_add_palette(window, cx)).unwrap();
            window.draw(cx).clear(cx);
            let button = entity.update(cx, |this, _| this.test.create_button.expect("the cube button was not drawn")).unwrap();
            run_test_input(TestInput::Click(button), window, cx);
            window.draw(cx).clear(cx);
            // The ground in front of the camera, left of the blocks.
            let ground = entity
                .update(cx, |this, _| {
                    assert!(this.placing == Some(NodeKind::Cube), "the palette did not arm the cube");
                    gpui::point(this.view.origin.x + this.view.size.width * 0.3, this.view.origin.y + this.view.size.height * 0.75)
                })
                .unwrap();
            run_test_input(TestInput::Click(ground), window, cx);
            entity.update(cx, |this, _| assert!(this.pending_placement.is_some(), "the click did not place: {}", this.status)).unwrap();
        }
        "coin-x" => {
            // The inspector is still scrolled to the coin's collision section: back to the top.
            entity.update(cx, |this, _| this.properties.scroll.set_offset(gpui::point(gpui::px(0.), gpui::px(0.)))).unwrap();
            window.draw(cx).clear(cx);
            let field = entity.update(cx, |this, _| *this.test.points.get("axis:Position:0").expect("the X field was not drawn")).unwrap();
            run_test_input(TestInput::Click(field), window, cx);
            crate::test_text("24", window, cx);
            crate::test_key("enter", window, cx);
            entity.update(cx, |this, _| assert!(this.actions.waiting(), "the X field sent no edit: {}", this.status)).unwrap();
        }
        step => panic!("unknown level step {step}"),
    }
}
