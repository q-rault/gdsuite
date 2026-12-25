//! The checks of the 3D view tests: gizmos, groups, box selection.

use crate::*;

impl Workbench {
    pub(crate) fn group_gesture_verified(&mut self, poses: Vec<NodePose>, cancelled: bool, previewed: bool) {
        if !self.modes.group {
            return;
        }
        assert!(previewed, "group drag did not update both objects");
        assert_eq!(poses.len(), 2);
        if self.test.step == 3 {
            assert!(cancelled);
            self.assert_group_poses(&poses, 0);
            assert!(!self.document.dirty() && !self.document.can_undo());
            self.test.step = 4;
            self.send("gizmo_probe 5");
            return;
        }

        assert!(!cancelled && self.document.dirty());
        let before = self.test.group_poses.last().unwrap();
        let displacement =
            |nodes: &[NodePose], axis| nodes[1].pose.position[axis] - nodes[0].pose.position[axis];
        let squared_distance = |nodes: &[NodePose]| {
            (0..3)
                .map(|axis| displacement(nodes, axis).powi(2))
                .sum::<f64>()
        };
        match self.test.step {
            4 => {
                let delta = |member: usize, axis: usize| {
                    poses[member].pose.position[axis] - before[member].pose.position[axis]
                };
                assert!(delta(0, 0) > 0.1 && delta(0, 1) > 0.1);
                for axis in 0..3 {
                    assert!((delta(0, axis) - delta(1, axis)).abs() < 0.0001);
                }
                assert_eq!(delta(0, 2), 0.);
                for (after, old) in poses.iter().zip(before) {
                    assert_eq!(after.pose.basis, old.pose.basis);
                }
            }
            5 | 6 => {
                for axis in 0..3 {
                    let center = |nodes: &[NodePose]| {
                        nodes[0].pose.position[axis] + nodes[1].pose.position[axis]
                    };
                    assert!((center(&poses) - center(before)).abs() < 0.0001);
                }
                for (after, old) in poses.iter().zip(before) {
                    assert_ne!(after.pose.basis, old.pose.basis);
                }
                if self.test.step == 5 {
                    assert!((squared_distance(&poses) - squared_distance(before)).abs() < 0.0001);
                    assert!(displacement(&poses, 1).abs() > 0.1);
                } else {
                    assert!(squared_distance(&poses) > squared_distance(before));
                }
            }
            _ => panic!("unexpected transform stage"),
        }
        self.test.group_poses.push(poses);
        self.test.step += 1;
        match self.test.step {
            5 => {
                self.set_component(Component::Rotation);
                self.send("gizmo_probe 2");
            }
            6 => {
                self.set_component(Component::Scale);
                self.send("gizmo_probe 0");
            }
            7 => self.history(false),
            _ => unreachable!(),
        }
    }

    pub(crate) fn assert_group_poses(&self, poses: &[NodePose], expected: usize) {
        let expected = &self.test.group_poses[expected];
        assert_eq!(poses.len(), expected.len());
        for (pose, expected) in poses.iter().zip(expected) {
            assert_eq!(pose.path, expected.path);
            assert_eq!(pose.pose.position, expected.pose.position);
            assert_eq!(pose.pose.basis, expected.pose.basis);
        }
    }

    pub(crate) fn group_history_verified(&mut self, poses: Vec<NodePose>) {
        if !self.modes.group {
            return;
        }
        match self.test.step {
            7..=8 => {
                self.assert_group_poses(&poses, 9 - self.test.step);
                self.test.step += 1;
                self.history(false);
            }
            9 => {
                self.assert_group_poses(&poses, 0);
                assert!(!self.document.dirty() && !self.document.can_undo());
                assert!(!self.document.save().expect("group no-op save failed"));
                self.test.step += 1;
                self.history(true);
            }
            10..=11 => {
                self.assert_group_poses(&poses, self.test.step - 9);
                self.test.step += 1;
                self.history(true);
            }
            12 => {
                self.assert_group_poses(&poses, 3);
                assert!(!self.document.can_redo());
                assert!(self.document.save().expect("group save failed"));
                let snapshot = poses.iter().map(|member| serde_json::json!({
                    "path": member.path, "position": member.pose.position, "basis": member.pose.basis
                })).collect::<Vec<_>>();
                println!("GROUP PASS {}", serde_json::json!(snapshot));
                self.test.step = 13;
            }
            _ => panic!("unexpected group history event"),
        }
    }

    pub(crate) fn test_viewport_point(&self, point: [f32; 2], size: [f32; 2]) -> Point<Pixels> {
        self.view.origin
            + gpui::point(
                self.view.size.width * (point[0] / size[0]),
                self.view.size.height * (point[1] / size[1]),
            )
    }

    pub(crate) fn verify_box_selection(&mut self) {
        let first = "ExtraFloor1";
        let second = "ExtraFloor2";
        let (expected, probe): (&[&str], Option<&str>) = match self.test.step {
            2 => (&[first], Some("empty")),
            3 => (&[], Some("pair")),
            4 => (&[first, second], Some("empty")),
            5 => (&[first, second], Some("first")),
            6 => (&[first], Some("second")),
            7 => (&[first, second], Some("second")),
            8 => (&[first, second], None),
            _ => panic!("unexpected rectangle selection event"),
        };
        assert_eq!(self.selected_paths.as_slice(), expected);
        assert!(!self.document.dirty() && !self.document.can_undo());
        if let Some(probe) = probe {
            self.send(&format!("box_probe {probe}"));
        } else {
            println!("BOX SELECTION PASS");
        }
    }

    pub(crate) fn verify_multiselection(&mut self) -> Option<TestInput> {
        let first = "ExtraFloor1";
        let second = "ExtraFloor2";
        let (expected, probe): (&[&str], Option<&str>) = match self.test.step {
            2 => (&[first], Some(second)),
            3 => (&[second], Some(first)),
            4 => (&[second, first], Some("")),
            5 => (&[second, first], Some(first)),
            6 => (&[second], Some(second)),
            7 => (&[], Some(first)),
            8 => (&[first], Some(second)),
            9 => (&[first, second], Some(first)),
            10 => (&[first], Some(second)),
            11 => (&[first, second], None),
            12 => (&[], None),
            _ => panic!("unexpected selection event"),
        };
        assert_eq!(self.selected_paths.as_slice(), expected);
        assert_eq!(self.selection, expected.last().copied().unwrap_or_default());
        assert_eq!(self.editable(self.component), expected.len() == 1);
        assert!(!self.document.dirty() && !self.document.can_undo());
        if let Some(path) = probe {
            self.send(&format!("selection_probe {path}"));
        } else if self.test.step == 11 {
            return Some(TestInput::Escape);
        } else {
            println!("MULTISELECTION PASS");
        }
        None
    }

    pub(crate) fn inspector_test_click(&self, component: Component) -> TestInput {
        let (actual, point) = self
            .test.button
            .expect("inspector increment button was not drawn");
        assert_eq!(actual, component);
        assert!(self.inspector_pane.contains(&point));
        println!("INSPECTOR CLICK PASS {}", component.label());
        TestInput::Click(point)
    }

    pub(crate) fn verify_viewport(&mut self) {
        let verify_step_size = |delta: f64, step: f64| {
            let increments = delta / step;
            assert!(increments.abs() > 0.5, "expected a nonzero snap increment");
            assert!(
                (increments - increments.round()).abs() < 0.0001,
                "{delta} must be a multiple of {step}"
            );
        };
        let pose = self.pose.expect("missing test pose");
        if (3..=6).contains(&self.test.step) {
            assert!(
                std::mem::take(&mut self.test.preview),
                "drag did not send a changed preview at step {}",
                self.test.step
            );
        }
        match self.test.step {
            2 => {
                assert!(self.editable(self.component));
                self.test.poses.push(pose);
                if self.modes.global {
                    assert!(
                        pose.basis[1].abs() > 0.1,
                        "global test requires a rotated node"
                    );
                }
                self.send("frame");
                self.send(if self.modes.planes {
                    "gizmo_probe 5"
                } else {
                    "gizmo_probe 0"
                });
            }
            3 => {
                let initial = self.test.poses[0];
                assert_eq!(pose.basis, initial.basis);
                assert_eq!(pose.position, initial.position);
                assert!(!self.document.dirty());
                self.send(if self.modes.planes {
                    "gizmo_probe 5"
                } else {
                    "gizmo_probe 0"
                });
            }
            4..=6 if self.modes.planes => {
                let previous = self.test.poses[self.test.step - 4];
                assert_eq!(pose.basis, previous.basis);
                let delta = std::array::from_fn::<_, 3, _>(|axis| {
                    pose.position[axis] - previous.position[axis]
                });
                let held_axis = 6 - self.test.step;
                for axis in 0..3 {
                    let distance = if self.global_axes {
                        delta[axis]
                    } else {
                        delta
                            .iter()
                            .enumerate()
                            .map(|(row, value)| value * previous.basis[row * 3 + axis])
                            .sum()
                    };
                    let expected = if axis == held_axis { 0. } else { 0.5 };
                    assert!(
                        (distance - expected).abs() < 0.0001,
                        "axis {axis} moved {distance}, expected {expected}"
                    );
                }
                println!("PLANE DRAG PASS held axis {held_axis}");
                self.test.poses.push(pose);
                match self.test.step {
                    4 => self.send("gizmo_probe 4"),
                    5 => self.send("gizmo_probe 3"),
                    _ => self.history(false),
                }
            }
            4 => {
                let initial = self.test.poses[0];
                assert_eq!(pose.basis, initial.basis);
                assert!(pose.position[0] > initial.position[0]);
                assert_eq!(pose.position[1..], initial.position[1..]);
                if self.modes.snap {
                    verify_step_size(pose.position[0] - initial.position[0], 0.25);
                }
                self.test.poses.push(pose);
                self.set_component(Component::Rotation);
                self.send("gizmo_probe 0");
            }
            5 => {
                let previous = self.test.poses[1];
                assert_eq!(pose.position, previous.position);
                assert_ne!(pose.basis, previous.basis);
                if self.modes.global {
                    assert_eq!(
                        pose.basis[..3],
                        previous.basis[..3],
                        "rotation must be about world X"
                    );
                }
                if self.modes.snap {
                    let before = previous.rotation_degrees.unwrap()[0];
                    verify_step_size(pose.rotation_degrees.unwrap()[0] - before, 15.);
                }
                assert!(
                    pose.scale
                        .unwrap()
                        .into_iter()
                        .zip(previous.scale.unwrap())
                        .all(|(a, b)| (a - b).abs() < 0.0001)
                );
                self.test.poses.push(pose);
                self.set_component(Component::Scale);
                self.send("gizmo_probe 1");
            }
            6 => {
                let previous = self.test.poses[2];
                assert_eq!(pose.position, previous.position);
                if self.modes.global {
                    assert_eq!(pose.basis[..3], previous.basis[..3]);
                    assert_eq!(pose.basis[6..], previous.basis[6..]);
                    let factor = pose.basis[4] / previous.basis[4];
                    assert!(factor > 1., "world Y did not grow");
                    assert!(
                        pose.basis[3..6]
                            .iter()
                            .zip(&previous.basis[3..6])
                            .all(|(actual, before)| (actual - before * factor).abs() < 0.0001),
                        "only the world Y row must scale"
                    );
                    assert!(
                        pose.scale.is_none(),
                        "this world-axis edit should produce shear"
                    );
                } else {
                    assert!(pose.scale.unwrap()[1] > previous.scale.unwrap()[1]);
                    if self.modes.snap {
                        verify_step_size(
                            pose.scale.unwrap()[1] / previous.scale.unwrap()[1] - 1.,
                            0.1,
                        );
                    }
                    assert!((pose.scale.unwrap()[0] - previous.scale.unwrap()[0]).abs() < 0.0001);
                    assert!((pose.scale.unwrap()[2] - previous.scale.unwrap()[2]).abs() < 0.0001);
                }
                self.test.poses.push(pose);
                self.history(false);
            }
            7 | 8 => {
                assert_eq!(pose.basis, self.test.poses[9 - self.test.step].basis);
                assert_eq!(
                    pose.position,
                    self.test.poses[9 - self.test.step].position
                );
                self.history(false);
            }
            9 => {
                assert_eq!(pose.basis, self.test.poses[0].basis);
                assert_eq!(pose.position, self.test.poses[0].position);
                assert!(!self.document.dirty());
                assert!(!self.document.save().expect("no-op save failed"));
                self.history(true);
            }
            10 | 11 => self.history(true),
            12 => {
                assert_eq!(pose.basis, self.test.poses[3].basis);
                assert_eq!(pose.position, self.test.poses[3].position);
                assert!(self.document.save().expect("gizmo save failed"));
                println!(
                    "GIZMO PASS {}",
                    serde_json::json!({"position": pose.position, "basis": pose.basis})
                );
            }
            _ => {}
        }
    }
}
