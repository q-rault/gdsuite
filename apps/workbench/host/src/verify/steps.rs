//! The step a test takes after each message of Godot, once the editor has
//! handled it.

use crate::*;

impl Workbench {
    pub(crate) fn advance_test(&mut self, cx: &mut Context<Self>) -> Option<TestInput> {
        // This test reads the window itself, in `verify::start`.
        if self.modes.start || self.modes.session {
            return None;
        }
        if let Some(path) = self.verify.clone() {
            if self.test.step == 0 && self.frames && !self.nodes.is_empty() {
                let index = self
                    .nodes
                    .iter()
                    .position(|node| node.path == path)
                    .expect("test node not found");
                crate::verify::mark("shown");
                assert!(self.scene_pane.size.width >= px(210.));
                assert!(self.inspector_pane.size.width >= px(235.));
                assert!(self.view.size.width >= px(270.));
                assert!(self.scene_pane.right() <= self.view.left());
                assert!(self.view.right() <= self.inspector_pane.left());
                assert!(self.scene_pane.size.height < self.inspector_pane.size.height);
                assert!(self.panel_shown(Panel::Files));
                println!(
                    "LAYOUT PASS tree {:?}, viewport {:?}, inspector {:?}",
                    self.scene_pane.size, self.view.size, self.inspector_pane.size
                );
                if self.modes.reparent {
                    self.tree_scroll.scroll_to_item_strict(index, gpui::ScrollStrategy::Center);
                    self.test.step = 1;
                    cx.notify();
                    return Some(TestInput::ReparentRows);
                }
                self.tree_scroll.scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                self.test.step = 1;
                return Some(TestInput::SceneRow);
            } else if self.test.selection_ack && self.modes.optics {
                cx.notify();
                return Some(match self.test.step {
                    1 => {
                        self.test.step = 2;
                        TestInput::Optic(Property::Energy, Some("2,5"))
                    }
                    7 => {
                        self.test.step = 8;
                        TestInput::CameraViewClick
                    }
                    _ => panic!("unexpected optics selection"),
                });
            } else if self.test.selection_ack && self.modes.create {
                self.test.step += 1;
                assert_eq!(self.test.step, 2);
                return Some(TestInput::ChooseCube);
            } else if self.test.selection_ack && self.modes.delete {
                self.test.step += 1;
                match self.test.step {
                    2 => self.send("selection_probe ExtraFloor2"),
                    3 => {
                        assert_eq!(
                            self.selected_paths.as_slice(),
                            ["ExtraFloor1", "ExtraFloor2"]
                        );
                        cx.notify();
                        return Some(TestInput::Shortcut("backspace"));
                    }
                    _ => panic!("unexpected selection during deletion"),
                }
            } else if self.modes.profiles && self.properties.path.as_deref() == Some(path.as_str()) {
                // The picture shows the properties of the node, which Godot has listed.
                self.modes.profiles = false;
                return Some(TestInput::Profiles);
            } else if self.modes.profiles {
                return None;
            } else if self.test.selection_ack && self.modes.canvas {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Canvas);
                }
            } else if self.test.selection_ack && self.modes.previews {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Previews);
                }
            } else if self.test.selection_ack && self.modes.project {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Project);
                }
            } else if self.test.selection_ack && self.modes.files {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Files);
                }
            } else if self.test.selection_ack && self.modes.debugger {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Debugger);
                }
            } else if self.test.selection_ack && self.modes.scripts {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Scripts);
                }
            } else if self.test.selection_ack && self.modes.external {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::External);
                }
            } else if self.test.selection_ack && self.modes.late {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Late);
                }
            } else if self.test.selection_ack && self.modes.crash {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Crash);
                }
            } else if self.test.selection_ack && self.modes.export {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Export);
                }
            } else if self.test.selection_ack && self.modes.import {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Import);
                }
            } else if self.test.selection_ack && self.modes.model {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Model);
                }
            } else if self.test.selection_ack && self.modes.batch {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Batch);
                }
            } else if self.test.selection_ack && self.modes.interface {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Interface);
                }
            } else if self.test.selection_ack && self.modes.grid {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Grid);
                }
            } else if self.test.selection_ack && self.modes.magnet {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Magnet);
                }
            } else if self.test.selection_ack && self.modes.perspective {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Perspective);
                }
            } else if self.test.selection_ack && self.modes.layers {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Layers);
                }
            } else if self.test.selection_ack && self.modes.comfort {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Comfort);
                }
            } else if self.test.selection_ack && self.modes.daylight {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Daylight);
                }
            } else if self.test.selection_ack && self.modes.handles {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Handles);
                }
            } else if self.test.selection_ack && self.modes.groups {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Groups);
                }
            } else if self.test.selection_ack && self.modes.classes {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Classes);
                }
            } else if self.test.selection_ack && self.modes.daily {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Daily);
                }
            } else if self.test.selection_ack && self.modes.compare {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Compare);
                }
            } else if self.test.selection_ack && (self.modes.sprites || self.modes.region) {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Sprites(self.modes.region));
                }
            } else if self.test.selection_ack && self.modes.cells_edit {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::CellsEdit);
                }
            } else if self.test.selection_ack && self.modes.particles {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Particles);
                }
            } else if self.test.selection_ack && self.modes.resize {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Resize);
                }
            } else if self.test.selection_ack && self.modes.tree {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Tree);
                }
            } else if self.test.selection_ack && self.modes.tile_set {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::TileSet);
                }
            } else if self.test.selection_ack && self.modes.calls {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Calls);
                }
            } else if self.test.selection_ack && self.modes.cells {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Cells);
                }
            } else if self.test.selection_ack && self.modes.sliders {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Sliders);
                }
            } else if self.test.selection_ack && self.modes.new_resource {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::NewResource);
                }
            } else if self.test.selection_ack && self.modes.materials {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Materials);
                }
            } else if self.test.selection_ack && self.modes.shader_editor {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::ShaderEditor);
                }
            } else if self.test.selection_ack && self.modes.presets {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Presets);
                }
            } else if self.test.selection_ack && self.modes.docking {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Docking);
                }
            } else if self.test.selection_ack && self.modes.new_scene {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::NewScene);
                }
            } else if self.test.selection_ack && self.modes.file_places {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::FilePlaces);
                }
            } else if self.test.selection_ack && self.modes.placing {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Placing);
                }
            } else if self.test.selection_ack && self.modes.follow {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Follow);
                }
            } else if self.test.selection_ack && self.modes.canvas_edit {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::CanvasEdit);
                }
            } else if self.test.selection_ack && self.modes.script_editor {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::ScriptEditor);
                }
            } else if self.test.selection_ack && self.modes.audio {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Audio);
                }
            } else if self.test.selection_ack && self.modes.shader {
                if self.test.step == 1 {
                    self.test.step = 2;
                    return Some(TestInput::Shader);
                }
            } else if self.test.selection_ack && self.modes.launch && self.test.step == 1 {
                self.modes.launch = false;
                return Some(TestInput::Launch);
            } else if self.test.selection_ack && self.modes.signals && self.test.step == 1 {
                return Some(TestInput::Signals);
            } else if self.test.selection_ack && self.modes.script {
                return verify::script::next(self);
            } else if self.test.selection_ack && self.modes.modal {
                return self.verify_modal_selection();
            } else if self.test.selection_ack && self.modes.views {
                return self.verify_views_selection();
            } else if self.test.selection_ack && self.modes.rename {
                self.test.step += 1;
                assert_eq!(self.test.step, 2);
                assert!(self.can_rename());
                return Some(TestInput::RenameFixture);
            } else if self.test.selection_ack && self.modes.duplicate {
                self.test.step += 1;
                match self.test.step {
                    2 => self.send("selection_probe ExtraFloor2"),
                    3 => {
                        assert_eq!(
                            self.selected_paths.as_slice(),
                            ["ExtraFloor1", "ExtraFloor2"]
                        );
                        cx.notify();
                        return Some(TestInput::TreeMenu("Dupliquer"));
                    }
                    _ => panic!("unexpected selection during duplication: {:?} step {}", self.selected_paths, self.test.step),
                }
            } else if self.test.selection_ack && self.modes.box_selection {
                self.test.step += 1;
                self.verify_box_selection();
            } else if self.test.selection_ack && self.modes.group {
                self.test.step += 1;
                match self.test.step {
                    2 => {
                        assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1"]);
                        self.send("selection_probe ExtraFloor2");
                    }
                    3 => {
                        assert_eq!(
                            self.selected_paths.as_slice(),
                            ["ExtraFloor1", "ExtraFloor2"]
                        );
                        assert!(self.group_editable && !self.editable(self.component));
                        self.send("frame");
                        self.send("gizmo_probe 5");
                    }
                    _ => panic!("unexpected group selection change"),
                }
            } else if self.test.selection_ack && self.modes.selection {
                self.test.step += 1;
                cx.notify();
                return self.verify_multiselection();
            } else if self.test.selection_ack && self.modes.level {
                // The first selection starts the level; the coin's move ends it.
                match self.test.step {
                    1 => {
                        self.test.step = 2;
                        self.test.props_next = None;
                        return Some(TestInput::Level("cube"));
                    }
                    7 => self.verify_level_moved(),
                    _ => {}
                }
            } else if self.test.selection_ack && self.modes.tabs {
                if self.test.step == 1 {
                    // Hide ExtraFloor1 in the stage, so the stage tab has an edit to keep.
                    self.test.step = 2;
                    let result = self
                        .document
                        .set_visibility("ExtraFloor1", false)
                        .and_then(|change| self.stage_edit(change.expect("ExtraFloor1 was visible")));
                    result.expect("hiding ExtraFloor1");
                }
            } else if self.test.selection_ack && self.modes.properties {
                // The properties test goes on when Godot lists the node's properties.
            } else if self.test.selection_ack && !self.modes.reparent && self.selection == path {
                self.test.step += 1;
                if self.modes.global && self.test.step == 2 {
                    cx.notify();
                    return Some(TestInput::GlobalAxesClick);
                }
                if self.modes.gizmo {
                    self.verify_viewport();
                    cx.notify();
                    return None;
                }
                match self.test.step {
                    2 => {
                        assert!(self.editable(Component::Position));
                        self.test.start = self.pose;
                    }
                    3 => {
                        let before = self.test.start.unwrap();
                        assert!(self.document.dirty(), "inspector click did not edit");
                        assert_eq!(self.pose.unwrap().position[0], before.position[0] + 0.25);
                        assert!(self.editable(Component::Rotation));
                    }
                    4 => {
                        let before = self.test.start.unwrap().rotation_degrees.unwrap();
                        let after = self.pose.unwrap().rotation_degrees.unwrap();
                        assert!((after[0] - before[0] - 5.).abs() < 0.0001);
                        assert!(self.editable(Component::Scale));
                    }
                    5 => {
                        let before = self.test.start.unwrap().scale.unwrap();
                        let after = self.pose.unwrap().scale.unwrap();
                        assert!((after[1] - before[1] - 0.1).abs() < 0.0001);
                        self.history(false);
                    }
                    6 | 7 => self.history(false),
                    8 => {
                        let actual = self.pose.unwrap();
                        let initial = self.test.start.unwrap();
                        assert_eq!(actual.position, initial.position);
                        assert_eq!(actual.basis, initial.basis);
                        assert!(!self.document.dirty());
                        assert!(!self.document.save().expect("no-op save failed"));
                        self.history(true);
                    }
                    9 | 10 => self.history(true),
                    11 => {
                        assert!(self.document.save().expect("L1 save failed"));
                        println!("L1 PASS {} {:?}", self.selection, self.pose);
                        cx.notify();
                        return Some(TestInput::VisibilityClick);
                    }
                    _ => {}
                }
                if (2..=4).contains(&self.test.step) {
                    let component = Component::ALL[self.test.step - 2];
                    assert_eq!(self.component, Component::Position, "the inspector changed the gizmo");
                    self.test.button = None;
                    cx.notify();
                    return Some(if self.test.step == 3 {
                        TestInput::LayoutInspectorClick(component)
                    } else {
                        TestInput::InspectorClick(component)
                    });
                }
            }
        }
        None
    }
}
