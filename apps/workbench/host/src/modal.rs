//! Blender's G, R and S: the selection follows the pointer from where it is,
//! with no handle to grab. X, Y or Z keeps one axis, pressed again it frees
//! it. Typed digits give the exact distance, angle or factor. Enter or a
//! click confirms; Escape or a right click cancels. Godot moves the node like
//! a gizmo drag, so the gesture ends, undoes and saves like one.

use crate::commands::{Command, KeymapId, RunCommand};
use crate::layout::Panel;
use crate::transform::Component;
use crate::{NodePose, TestInput, ViewportDrag, Workbench, test_key};
use gpui::{Modifiers, MouseButton, Pixels, Point, Window, px};

/// The verify step after the last step of the test.
pub(super) const QUIT_STEP: usize = 100;

pub struct Modal {
    /// -1 for free, or 0, 1, 2 for X, Y, Z.
    pub axis: i8,
    pub typed: String,
    /// The pointer, to confirm from the keyboard where it is.
    pub point: Point<Pixels>,
    pub scale: f32,
    /// The keys held with it, for the snapping.
    pub keys: Modifiers,
}

fn verb(component: Component) -> &'static str {
    match component {
        Component::Position => "Déplacer",
        Component::Rotation => "Tourner",
        Component::Scale => "Mettre à l’échelle",
    }
}

/// Whether `typed` may grow into a number: digits, one point, a leading minus.
fn accepts(typed: &str, text: &str) -> bool {
    text.chars().all(|ch| match ch {
        '0'..='9' => true,
        '.' => !typed.contains('.'),
        '-' => typed.is_empty(),
        _ => false,
    })
}

impl Workbench {
    pub(super) fn modal_active(&self) -> bool {
        self.viewport_drag.as_ref().is_some_and(|drag| drag.modal.is_some())
    }

    pub(super) fn begin_modal(&mut self, component: Component, window: &mut Window) {
        if self.canvas_scene() {
            return;
        }
        let scale = window.scale_factor();
        // From a menu or the search, the pointer is elsewhere: start at the view's center.
        let mouse = window.mouse_position();
        let point = if self.view.contains(&mouse) { mouse } else { self.view.center() };
        let in_view = self.panel_shown(Panel::Viewport) && self.view.size.width > px(0.);
        let through_camera = self.camera_view.is_some() && self.view_index_at(point, scale) == Some(self.active_view);
        if self.busy() || self.viewport_drag.is_some() || self.selected_paths.is_empty() || !in_view || through_camera {
            self.status = format!("{} : affiche la vue 3D et sélectionne un nœud.", verb(component));
            return;
        }
        self.number_input = None;
        self.rename_input = None;
        self.gesture_id += 1;
        let id = self.gesture_id;
        let [x, y] = self.point_in_viewport(point, scale);
        match self.send_command(&format!("modal_begin {id} {} {x} {y}", component.key())) {
            Ok(()) => {
                self.viewport_drag = Some(ViewportDrag {
                    id,
                    component,
                    started: None,
                    ending: false,
                    modal: Some(Modal { axis: -1, typed: String::new(), point, scale, keys: Modifiers::default() }),
                });
                self.modal_status();
            }
            Err(error) => self.status = format!("Le viewport Godot est indisponible. {error}"),
        }
    }

    fn modal_status(&mut self) {
        let Some(drag) = &self.viewport_drag else {
            return;
        };
        let Some(modal) = &drag.modal else {
            return;
        };
        let axis = match modal.axis {
            0 => " sur X",
            1 => " sur Y",
            2 => " sur Z",
            _ => "",
        };
        let value = if modal.typed.is_empty() { String::new() } else { format!(" · {}", modal.typed) };
        self.status = format!(
            "{}{axis}{value} · X Y Z pour un axe, des chiffres pour une valeur · Entrée ou clic pour valider · Échap ou clic droit pour annuler",
            verb(drag.component)
        );
    }

    /// Follows the pointer for Enter.
    pub(super) fn modal_pointer(&mut self, point: Point<Pixels>, scale: f32, keys: Modifiers) {
        if let Some(modal) = self.viewport_drag.as_mut().and_then(|drag| drag.modal.as_mut()) {
            modal.point = point;
            modal.scale = scale;
            modal.keys = keys;
        }
    }

    /// A click during the gesture: the left button confirms, the right cancels.
    pub(super) fn modal_click(&mut self, button: MouseButton, point: Point<Pixels>, scale: f32, keys: Modifiers) -> bool {
        if !self.modal_active() {
            return false;
        }
        match button {
            MouseButton::Left => self.finish_pointer(Some((point, scale, keys, false))),
            _ => {
                self.finish_pointer(None);
                self.status = "Transformation annulée.".into();
            }
        }
        true
    }

    /// Takes every key during the gesture. Returns false when there is none.
    pub(super) fn modal_key(&mut self, key: &gpui::Keystroke) -> bool {
        let Some(drag) = self.viewport_drag.as_mut() else {
            return false;
        };
        let id = drag.id;
        let ending = drag.ending;
        let Some(modal) = drag.modal.as_mut() else {
            return false;
        };
        if ending {
            return true;
        }
        let mut command = None;
        match key.key.as_str() {
            "escape" => {
                self.finish_pointer(None);
                self.status = "Transformation annulée.".into();
                return true;
            }
            "enter" => {
                let point = (modal.point, modal.scale, modal.keys, false);
                self.finish_pointer(Some(point));
                return true;
            }
            "x" | "y" | "z" if !key.modifiers.modified() => {
                let axis = (key.key.as_bytes()[0] - b'x') as i8;
                modal.axis = if modal.axis == axis { -1 } else { axis };
                command = Some(format!("modal_axis {id} {}", modal.axis));
            }
            "backspace" | "delete" => {
                modal.typed.pop();
                command = Some(format!("modal_value {id} {}", modal.typed));
            }
            _ if !key.modifiers.platform && !key.modifiers.control => {
                if let Some(text) = &key.key_char
                    && accepts(&modal.typed, text)
                {
                    modal.typed.push_str(text);
                    command = Some(format!("modal_value {id} {}", modal.typed));
                }
            }
            _ => {}
        }
        if let Some(command) = command {
            self.send(&command);
        }
        self.modal_status();
        true
    }

    /// The test: each step answers the selection that the previous gesture left.
    pub(super) fn verify_modal_selection(&mut self) -> Option<TestInput> {
        // A selection reported during a gesture is not its end.
        if self.modal_active() {
            return None;
        }
        if self.modes.modal_group {
            return self.verify_modal_group_selection();
        }
        // Each answered gesture keeps its pose, so they count the steps.
        let step = self.test.poses.len() + 1;
        let pose = self.pose.expect("the modal test needs a pose");
        let previous = self.test.poses.last().copied();
        let near = |a: f64, b: f64| (a - b).abs() < 0.001;
        match step {
            1 => {}
            2 => {
                let before = previous.unwrap();
                assert!(near(pose.position[0], before.position[0] + 2.), "G X 2 moves 2 along X: {:?}", pose.position);
                assert!(near(pose.position[1], before.position[1]) && near(pose.position[2], before.position[2]));
                println!("MODAL MOVE PASS {:?}", pose.position);
            }
            3 => {
                // R Z 90 turns X into Y.
                assert!(near(pose.basis[0], 0.) && near(pose.basis[3], 1.) && near(pose.basis[1], -1.), "{:?}", pose.basis);
                assert_eq!(pose.position, previous.unwrap().position);
                println!("MODAL ROTATE PASS {:?}", pose.basis);
            }
            4 => {
                let column = |axis: usize| (0..3).map(|row| pose.basis[row * 3 + axis].powi(2)).sum::<f64>().sqrt();
                assert!((0..3).all(|axis| near(column(axis), 2.)), "S 2 doubles every axis: {:?}", pose.basis);
                println!("MODAL SCALE PASS");
            }
            5 => {
                assert_eq!(pose.position, previous.unwrap().position, "a right click cancels");
                assert_eq!(pose.basis, previous.unwrap().basis);
                println!("MODAL CANCEL PASS");
            }
            6 => {
                assert_ne!(pose.position, previous.unwrap().position, "a click confirms the pointer move ({})", self.status);
                assert_eq!(pose.basis, previous.unwrap().basis, "G only moves");
                assert!(self.document.save().expect("modal save failed"));
                println!("MODAL POINTER PASS {:?}", pose.position);
                println!("GIZMO PASS {}", serde_json::json!({"position": pose.position, "basis": pose.basis}));
                self.test.step = QUIT_STEP;
                return None;
            }
            _ => panic!("unexpected selection in the modal test"),
        }
        self.test.poses.push(pose);
        Some(TestInput::Modal(step))
    }

    /// The group test: shift-click a second floor, then G, R, S and Escape on both.
    fn verify_modal_group_selection(&mut self) -> Option<TestInput> {
        // The group start keeps the first poses, then each gesture its own: they count the steps.
        match (self.selected_paths.len(), self.test.group_poses.is_empty()) {
            (1, true) => {
                assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1"]);
                self.send("selection_probe ExtraFloor2");
                None
            }
            (2, true) => {
                assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1", "ExtraFloor2"]);
                assert!(self.group_editable, "both floors may move together");
                Some(TestInput::Modal(1))
            }
            _ => None,
        }
    }

    /// Checks each group gesture against the poses before it.
    pub(super) fn verify_modal_group_end(&mut self, poses: Vec<NodePose>, cancelled: bool, previewed: bool) -> Option<TestInput> {
        let step = self.test.group_poses.len();
        let before = self.test.group_poses.last().expect("the group start keeps the first poses").clone();
        assert_eq!(poses.len(), 2);
        assert!(poses.iter().zip(&before).all(|(new, old)| new.path == old.path));
        let near = |a: f64, b: f64| (a - b).abs() < 0.001;
        let center = |nodes: &[NodePose], axis: usize| (nodes[0].pose.position[axis] + nodes[1].pose.position[axis]) / 2.;
        let offset = |nodes: &[NodePose], member: usize, axis: usize| nodes[member].pose.position[axis] - center(nodes, axis);
        match step {
            1 => {
                assert!(!cancelled && previewed && self.document.dirty());
                for (new, old) in poses.iter().zip(&before) {
                    assert!(near(new.pose.position[0], old.pose.position[0] + 2.), "G X 2 moves {} 2 along X", new.path);
                    assert!(near(new.pose.position[1], old.pose.position[1]) && near(new.pose.position[2], old.pose.position[2]));
                    assert_eq!(new.pose.basis, old.pose.basis, "G only moves");
                }
                println!("MODAL GROUP MOVE PASS");
            }
            2 => {
                // R Z 90 turns the pair around its center: X becomes Y, for the places and the axes.
                assert!(!cancelled);
                for axis in 0..3 {
                    assert!(near(center(&poses, axis), center(&before, axis)), "the center stays");
                }
                for member in 0..2 {
                    assert!(near(offset(&poses, member, 0), -offset(&before, member, 1)));
                    assert!(near(offset(&poses, member, 1), offset(&before, member, 0)));
                    assert!(near(offset(&poses, member, 2), offset(&before, member, 2)));
                    let (new, old) = (&poses[member].pose.basis, &before[member].pose.basis);
                    for column in 0..3 {
                        assert!(near(new[column], -old[3 + column]) && near(new[3 + column], old[column]) && near(new[6 + column], old[6 + column]), "{new:?} from {old:?}");
                    }
                }
                println!("MODAL GROUP ROTATE PASS");
            }
            3 => {
                assert!(!cancelled);
                for axis in 0..3 {
                    assert!(near(center(&poses, axis), center(&before, axis)), "the center stays");
                    for member in 0..2 {
                        assert!(near(offset(&poses, member, axis), 2. * offset(&before, member, axis)), "S 2 doubles the distances");
                    }
                }
                for (new, old) in poses.iter().zip(&before) {
                    assert!(new.pose.basis.iter().zip(&old.pose.basis).all(|(a, b)| near(*a, 2. * b)), "S 2 doubles each node");
                }
                println!("MODAL GROUP SCALE PASS");
            }
            4 => {
                assert!(cancelled, "Escape cancels");
                for (new, old) in poses.iter().zip(&before) {
                    assert_eq!((new.pose.position, new.pose.basis), (old.pose.position, old.pose.basis), "Escape puts {} back", new.path);
                }
                assert!(self.document.save().expect("modal group save failed"));
                println!("MODAL GROUP CANCEL PASS");
                let snapshot = poses
                    .iter()
                    .map(|member| serde_json::json!({"path": member.path, "position": member.pose.position, "basis": member.pose.basis}))
                    .collect::<Vec<_>>();
                println!("GROUP PASS {}", serde_json::json!(snapshot));
                self.test.step = QUIT_STEP;
                return None;
            }
            _ => panic!("unexpected group gesture in the modal test"),
        }
        self.test.group_poses.push(poses);
        Some(TestInput::Modal(step + 1))
    }
}

fn pointer(entity: &gpui::WeakEntity<Workbench>, cx: &mut gpui::App) -> Point<Pixels> {
    entity.update(cx, |this, _| this.view.center()).unwrap()
}

fn test_move(position: Point<Pixels>, window: &mut Window, cx: &mut gpui::App) {
    window.dispatch_event(
        gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position, ..Default::default() }),
        cx,
    );
}

fn test_press(button: MouseButton, position: Point<Pixels>, window: &mut Window, cx: &mut gpui::App) {
    window.dispatch_event(
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent { button, position, click_count: 1, ..Default::default() }),
        cx,
    );
    window.dispatch_event(
        gpui::PlatformInput::MouseUp(gpui::MouseUpEvent { button, position, click_count: 1, ..Default::default() }),
        cx,
    );
}

fn test_keys(keys: &[&'static str], window: &mut Window, cx: &mut gpui::App) {
    for key in keys {
        test_key(key, window, cx);
    }
}

fn frame(window: &mut Window, cx: &mut gpui::App) {
    if crate::demo::recording() {
        window.draw(cx).clear(cx);
        crate::demo::frame(window, 900, None);
    }
}

pub(super) fn verify_step(step: usize, entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut gpui::App) {
    let center = pointer(entity, cx);
    test_move(center, window, cx);
    match step {
        1 => {
            // Right away, as a menu click would be: window.dispatch_action waits for the next cycle.
            let focus = entity.update(cx, |this, _| this.focus.clone()).unwrap();
            focus.dispatch_action(&RunCommand(Command::Keymap(KeymapId::Workbench)), window, cx);
            window.draw(cx).clear(cx);
            test_keys(&["g", "x"], window, cx);
            crate::test_text("2", window, cx);
            frame(window, cx);
            test_key("enter", window, cx);
        }
        2 => {
            test_keys(&["r", "z"], window, cx);
            crate::test_text("90", window, cx);
            frame(window, cx);
            test_key("enter", window, cx);
        }
        3 => {
            test_key("s", window, cx);
            crate::test_text("2", window, cx);
            frame(window, cx);
            test_key("enter", window, cx);
        }
        4 => {
            test_key("g", window, cx);
            let moved = center + gpui::point(gpui::px(60.), gpui::px(0.));
            test_move(moved, window, cx);
            frame(window, cx);
            // The group test cancels from the keyboard, the other with a right click.
            if entity.update(cx, |this, _| this.modes.modal_group).unwrap() {
                test_key("escape", window, cx);
            } else {
                test_press(MouseButton::Right, moved, window, cx);
            }
        }
        5 => {
            // From the Objet menu of the 3D view's header, as in Blender.
            let button = entity.update(cx, |this, _| this.test.points["header:Viewport:Objet"]).unwrap();
            crate::run_test_input(TestInput::Click(button), window, cx);
            window.draw(cx).clear(cx);
            let entry = entity
                .update(cx, |this, _| {
                    assert_eq!(this.header_menu, Some((Panel::Viewport, 2)), "the Objet menu opens");
                    this.test.points["header-entry:Déplacer au pointeur"]
                })
                .unwrap();
            frame(window, cx);
            crate::run_test_input(TestInput::Click(entry), window, cx);
            window.draw(cx).clear(cx);
            entity
                .update(cx, |this, _| assert!(this.header_menu.is_none() && this.modal_active(), "the entry starts G"))
                .unwrap();
            println!("HEADER MENU PASS");
            let center = pointer(entity, cx);
            let moved = center + gpui::point(gpui::px(60.), gpui::px(-20.));
            test_move(moved, window, cx);
            frame(window, cx);
            test_press(MouseButton::Left, moved, window, cx);
        }
        _ => unreachable!(),
    }
    entity
        .update(cx, |this, _| {
            assert!(this.modal_active(), "step {step} left no gesture waiting for Godot: {} (keymap {:?}, busy {})", this.status, this.keymap(), this.busy())
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_values_take_digits_one_point_and_a_leading_minus() {
        assert!(accepts("", "-") && accepts("-", "2") && accepts("2", "."));
        assert!(!accepts("2.5", ".") && !accepts("2", "-") && !accepts("", "a"));
        assert!(accepts("", "90"));
    }

}
