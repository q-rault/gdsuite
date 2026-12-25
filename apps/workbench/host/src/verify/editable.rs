//! The editable children test: a coin instanced in the stage gets editable
//! children, its Circle takes overrides in the stage, they go away when the
//! values come back to the coin scene's, a move of Circle comes back the same
//! way, then undo, redo and save.

use crate::{transform::Component, TestInput, Workbench};

/// The verify step after the last reload of the test.
pub(crate) const QUIT_STEP: usize = 28;

const CIRCLE: &str = "[node name=\"Circle\" parent=\"Coin\" index=\"0\" unique_id=563892935]\n";

impl Workbench {
    /// The override section of Circle in the stage, if any.
    fn circle_section(&self) -> Option<String> {
        let text = self.document.text();
        let start = text.find(CIRCLE)?;
        let end = text[start + 1..].find("\n[").map_or(text.len(), |end| start + 1 + end);
        Some(text[start..end].to_owned())
    }

    /// Godot listed the properties of the selection.
    pub(crate) fn verify_editable_listed(&mut self, stage: u8) -> Option<TestInput> {
        let wanted = match stage {
            1 => "ExtraFloor1",
            2 => "Coin",
            _ => "Coin/Circle",
        };
        if self.properties.path.as_deref() != Some(wanted) {
            // A listing of the previous selection: wait for the next one.
            self.test.props_next = Some(stage);
            return None;
        }
        match stage {
            1 => {
                self.test.props_next = Some(2);
                self.select("Coin", false);
                None
            }
            2 => {
                assert!(self.document.is_instance_root("Coin") && !self.document.editable_children("Coin"));
                let circle = self.nodes.iter().find(|row| row.path == "Coin/Circle").expect("Circle is listed");
                assert!(!circle.local && !circle.editable, "Circle is read-only before");
                self.test.step = 10;
                Some(TestInput::Editable("toggle"))
            }
            3 => {
                let margin = self.properties.groups.iter().flat_map(|group| group.properties.iter()).find(|property| property.name == "extra_cull_margin");
                assert!(margin.is_some_and(|margin| margin.editable), "{margin:?}");
                Some(TestInput::Editable("margin"))
            }
            4 => Some(TestInput::Properties("margin-zero")),
            stage => panic!("unexpected editable stage {stage}"),
        }
    }

    /// Each scene reload of the test.
    pub(crate) fn verify_editable_reload(&mut self) -> Option<TestInput> {
        let step = self.test.step;
        self.test.step += 1;
        match step {
            10 => {
                assert!(self.document.text().ends_with("\n\n[editable path=\"Coin\"]\n"), "{}", &self.document.text()[self.document.text().len() - 200..]);
                assert!(self.document.editable_children("Coin"));
                let circle = self.nodes.iter().find(|row| row.path == "Coin/Circle").expect("Circle is listed");
                assert!(circle.editable && !circle.local, "Godot reports Circle editable");
                println!("EDITABLE TOGGLE PASS the coin's children are editable, [editable path=\"Coin\"] closes the scene");
                self.test.props_next = Some(3);
                self.select("Coin/Circle", false);
                None
            }
            11 => {
                let section = self.circle_section().expect("Circle gets an override section");
                assert_eq!(section, format!("{CIRCLE}extra_cull_margin = 2.5\n"));
                let text = self.document.text();
                assert!(text.find(CIRCLE) > text.find("[node name=\"Coin\"") && text.find(CIRCLE) < text.find("[editable"), "after the coin");
                println!("EDITABLE OVERRIDE PASS Circle takes extra_cull_margin = 2.5 in an override section, as Godot writes it");
                let change = self.document.set_visibility("Coin/Circle", false).expect("hiding Circle").expect("Circle was visible");
                self.stage_edit(change).expect("hiding Circle");
                None
            }
            12 => {
                assert_eq!(self.circle_section().unwrap(), format!("{CIRCLE}extra_cull_margin = 2.5\nvisible = false\n"));
                println!("EDITABLE VISIBILITY PASS Circle is hidden in the stage only");
                self.test.props_next = Some(4);
                None
            }
            13 => {
                assert_eq!(self.circle_section().unwrap(), format!("{CIRCLE}visible = false\n"));
                let change = self.document.set_visibility("Coin/Circle", true).expect("showing Circle").expect("Circle was hidden");
                self.stage_edit(change).expect("showing Circle");
                None
            }
            14 => {
                assert!(self.circle_section().is_none(), "the empty override section goes away");
                println!("EDITABLE REVERT PASS back to the coin scene's values, the override section is gone");
                // Godot computes the transform against the coin scene.
                let pose = self.pose.expect("Circle has a transform");
                self.test.start = Some(pose);
                let mut position = pose.position;
                position[0] += 1.;
                self.set_transform(Component::Position, position);
                None
            }
            15 => {
                let section = self.circle_section().expect("moving Circle overrides its transform");
                assert!(section.starts_with(&format!("{CIRCLE}transform = Transform3D(")), "{section}");
                let pose = self.test.start.expect("the coin scene's transform");
                self.set_transform(Component::Position, pose.position);
                None
            }
            16 => {
                assert!(self.circle_section().is_none(), "moving Circle back removes the override");
                println!("EDITABLE TRANSFORM PASS Godot writes Circle's move against the coin scene, moving it back removes it");
                self.history(false);
                None
            }
            17..=22 => {
                self.history(false);
                None
            }
            23 => {
                assert!(!self.document.dirty(), "undoing every edit restores the scene");
                println!("EDITABLE UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            24..=26 => {
                self.history(true);
                None
            }
            27 => {
                assert_eq!(self.circle_section().unwrap(), format!("{CIRCLE}visible = false\n"));
                self.save();
                assert!(!self.document.dirty(), "{}", self.status);
                println!("EDITABLE PASS");
                None
            }
            step => panic!("unexpected editable reload at step {step}"),
        }
    }
}

/// The clicks of the test: the inspector's Enfants modifiables and a value of Circle.
pub(crate) fn verify_step(step: &str, entity: &gpui::WeakEntity<Workbench>, window: &mut gpui::Window, cx: &mut gpui::App) {
    use crate::run_test_input;
    let point = |name: &str, window: &mut gpui::Window, cx: &mut gpui::App| {
        window.draw(cx).clear(cx);
        entity.update(cx, |this, _| *this.test.points.get(name).unwrap_or_else(|| panic!("{name} was not drawn"))).unwrap()
    };
    match step {
        "toggle" => {
            run_test_input(TestInput::Click(point("editable-children", window, cx)), window, cx);
            entity.update(cx, |this, _| assert!(this.busy(), "the toggle staged no edit: {}", this.status)).unwrap();
        }
        "margin" => {
            // The class section opens like in the properties test.
            entity.update(cx, |this, _| this.properties.open.insert("GeometryInstance3D".into())).unwrap();
            crate::properties::verify_step("margin", entity, window, cx);
        }
        step => panic!("unknown editable step {step}"),
    }
}
