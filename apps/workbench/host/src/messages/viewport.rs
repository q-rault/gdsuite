//! Godot's answers to the gestures in the 3D view: selection, gizmos, groups.

use super::{Flow, payload};
use crate::*;

impl Workbench {
    pub(crate) fn on_selection(&mut self, message: payload::Selection, cx: &mut Context<Self>) -> Flow {
        let payload::Selection { paths, pose, select, ends } = message;
        if ends.is_some() && self.viewport_drag.as_ref().map(|drag| drag.id) == ends {
            self.viewport_drag = None;
        }
        if self.selection_answered(paths, pose, select) {
            self.test.selection_ack = true;
            if (self.modes.bezier || self.modes.curves) && self.test.step == 1 {
                assert_eq!(self.selected_paths.as_slice(), ["Enemy/Skeleton/RayFloor"]);
                self.test.step = 2;
                cx.notify();
                return Flow::Break(Some(TestInput::Keys("bezier-add")));
            }
            if self.modes.tracks && self.test.step == 1 {
                assert_eq!(self.selected_paths.as_slice(), ["Enemy/Skeleton/RayFloor"]);
                self.test.step = 2;
                cx.notify();
                return Flow::Break(Some(TestInput::Keys("track-add")));
            }
        }
        Flow::Continue(())
    }

    pub(crate) fn on_pose(&mut self, message: payload::Pose, cx: &mut Context<Self>) -> Flow {
        let payload::Pose { path, pose, override_delta } = message;
        self.pending_pose = false;
        if let Some(edit) = self.pending_edit.take() {
            let result = if path != edit.path {
                Err("Godot a renvoyé un autre nœud que celui demandé.".into())
            } else {
                self.apply_single_transform(&edit, pose, override_delta)
            };
            if let Err(error) = result {
                assert!(
                    self.verify.is_none(),
                    "test could not apply the transform: {error}"
                );
                self.restore_pose(&edit.path, edit.before);
                self.status = error;
                cx.notify();
                return Flow::Break(None);
            }
        }
        self.set_selection(vec![path], Some(pose));
        self.test.selection_ack = true;
        Flow::Continue(())
    }

    pub(crate) fn on_gizmo_start(&mut self, message: payload::GizmoStart) -> Flow {
        let payload::GizmoStart { id, path, pose } = message;
        if let Some(drag) = self.viewport_drag.as_mut().filter(|drag| drag.id == id) {
            if path == self.selection {
                drag.started = Some(DragEdit::Single(PendingEdit {
                    path,
                    component: drag.component,
                    before: pose,
                }));
            } else {
                self.finish_pointer(None);
            }
        }
        Flow::Continue(())
    }

    pub(crate) fn on_gizmo_preview(&mut self, message: payload::GizmoPreview) -> Flow {
        let payload::GizmoPreview { id, pose } = message;
        if self
            .viewport_drag
            .as_ref()
            .is_some_and(|drag| drag.id == id && drag.started.is_some())
        {
            if self.modes.gizmo
                && let Some(previous) = self.pose
            {
                self.test.preview |=
                    pose.basis != previous.basis || pose.position != previous.position;
            }
            self.pose = Some(pose);
        }
        Flow::Continue(())
    }

    pub(crate) fn on_gizmo_end(&mut self, message: payload::GizmoEnd, cx: &mut Context<Self>) -> Flow {
        let payload::GizmoEnd { id, pose, cancelled, override_delta } = message;
        if self
            .viewport_drag
            .as_ref()
            .is_some_and(|drag| drag.id == id)
            && let Some(drag) = self.viewport_drag.take()
            && let Some(DragEdit::Single(edit)) = drag.started
        {
            if !cancelled
                && let Err(error) = self.apply_single_transform(&edit, pose, override_delta)
            {
                assert!(
                    self.verify.is_none(),
                    "test could not apply the transform: {error}"
                );
                self.restore_pose(&edit.path, edit.before);
                self.status = error;
                cx.notify();
                return Flow::Break(None);
            }
            self.pose = Some(pose);
            self.update_gizmo();
            self.test.selection_ack = true;
        }
        Flow::Continue(())
    }

    pub(crate) fn on_group_start(&mut self, message: payload::GroupStart) -> Flow {
        let payload::GroupStart { id, poses } = message;
        let allowed = self.group_editable
            && !poses.is_empty()
            && poses
                .iter()
                .all(|member| self.selected_paths.contains(&member.path));
        if let Some(drag) = self.viewport_drag.as_mut().filter(|drag| drag.id == id) {
            if (self.modes.group || self.modes.modal_group) && self.test.group_poses.is_empty() {
                assert!(allowed);
                assert_eq!(poses.len(), 2);
                self.test.group_poses.push(poses.clone());
            }
            drag.started = Some(DragEdit::Group {
                before: poses,
                allowed,
            });
            if !allowed {
                self.finish_pointer(None);
            }
        }
        Flow::Continue(())
    }

    pub(crate) fn on_group_end(&mut self, message: payload::GroupEnd) -> Flow {
        let payload::GroupEnd { id, poses, cancelled, previewed } = message;
        if self
            .viewport_drag
            .as_ref()
            .is_some_and(|drag| drag.id == id)
            && let Some(drag) = self.viewport_drag.take()
            && let Some(DragEdit::Group { before, allowed }) = drag.started
        {
            if !cancelled {
                let matching = before.len() == poses.len()
                    && before
                        .iter()
                        .zip(&poses)
                        .all(|(old, new)| old.path == new.path);
                let result = if allowed && matching {
                    self.document.apply_group(
                        before
                            .iter()
                            .zip(&poses)
                            .map(|(old, new)| TransformChange {
                                path: old.path.clone(),
                                before: old.pose,
                                after: new.pose,
                            })
                            .collect(),
                    )
                } else {
                    Err("La sélection a changé pendant le déplacement du groupe.".into())
                };
                if let Err(error) = result {
                    if self.verify.is_some() && !self.modes.session {
                        panic!("{error}");
                    }
                    if self.restore_group(&before) {
                        self.status = error;
                    }
                }
            }
            self.update_gizmo();
            self.group_gesture_verified(poses.clone(), cancelled, previewed);
            if self.modes.modal_group {
                return Flow::Break(self.verify_modal_group_end(poses, cancelled, previewed));
            }
        }
        Flow::Continue(())
    }

    pub(crate) fn on_group_restored(&mut self, message: payload::GroupRestored) -> Flow {
        let payload::GroupRestored { poses } = message;
        self.pending_pose = false;
        self.pending_group_history = None;
        if self.selected_paths.len() == 1
            && let Some(member) = poses.iter().find(|member| member.path == self.selection)
        {
            self.pose = Some(member.pose);
        }
        self.update_gizmo();
        self.group_history_verified(poses);
        Flow::Continue(())
    }

    pub(crate) fn on_gizmo_miss(&mut self, message: payload::GizmoMiss, cx: &mut Context<Self>) -> Flow {
        let payload::GizmoMiss { id } = message;
        // G, R and S found nothing they may transform.
        if self.viewport_drag.as_ref().is_some_and(|drag| drag.id == id && drag.modal.is_some()) {
            self.viewport_drag = None;
            self.status = "La sélection ne peut pas être transformée ici.".into();
            cx.notify();
            return Flow::Break(None);
        }
        if self
            .viewport_drag
            .as_ref()
            .is_some_and(|drag| drag.id == id)
        {
            assert!(
                !self.modes.gizmo || (self.modes.group && self.test.step == 2),
                "test missed the gizmo handle at step {}",
                self.test.step
            );
        }
        Flow::Continue(())
    }

    pub(crate) fn on_selection_end(&mut self, message: payload::SelectionEnd) -> Flow {
        let payload::SelectionEnd { id, cancelled } = message;
        if self
            .viewport_drag
            .as_ref()
            .is_some_and(|drag| drag.id == id)
        {
            self.viewport_drag = None;
        }
        if self.modes.box_selection && cancelled {
            self.test.step += 1;
            self.verify_box_selection();
        }
        Flow::Continue(())
    }
}
