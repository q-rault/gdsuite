//! The gizmo and the pointer: moving, rotating and scaling what is selected.

use crate::*;

impl Workbench {
    pub(crate) fn can_edit_selected_transform(&self, component: Component) -> bool {
        self.selected_paths.len() == 1
            && self
                .nodes
                .iter()
                .any(|node| node.path == self.selection && node.spatial
                    && (node.inherited || ((node.local || node.editable) && self.document.editable(&self.selection, component))))
    }

    pub(crate) fn editable_target(&self, component: Component) -> bool {
        self.pose
            .and_then(|pose| pose.axes(component))
            .is_some()
            && self.can_edit_selected_transform(component)
    }

    pub(crate) fn editable(&self, component: Component) -> bool {
        !self.busy() && self.editable_target(component)
    }

    pub(crate) fn update_gizmo(&mut self) {
        if self.viewport_drag.is_none() {
            let enabled = if self.camera_view.is_some() || self.painting() || self.placing.is_some() || self.pending_placement.is_some() {
                false
            } else if self.selected_paths.len() > 1 {
                self.group_editable
            } else if self.global_axes {
                self.pose.is_some() && self.can_edit_selected_transform(self.component)
            } else {
                self.editable_target(self.component)
            };
            let space = if self.global_axes { "global" } else { "local" };
            self.send(&format!(
                "tool {} {} {space}",
                self.component.key(),
                u8::from(enabled)
            ));
        }
    }

    pub(crate) fn toggle_gizmo_space(&mut self) {
        if !self.busy() {
            self.global_axes = !self.global_axes;
            self.update_gizmo();
        }
    }

    /// Shows or hides the axes of the origin and the grid in the 3D views.
    pub(crate) fn show_guides(&mut self, origin: bool, grid: bool) {
        if self.canvas_scene() {
            self.toggle_canvas_grid();
            return;
        }
        if let Err(error) = self.layout.set_guides(origin, grid) {
            self.status = format!("Ce choix n’a pas pu être gardé. {error}");
        }
        self.send_guides();
    }

    pub(crate) fn send_guides(&mut self) {
        let (origin, grid) = self.layout.guides();
        self.send(&format!("guides {} {}", u8::from(origin), u8::from(grid)));
        self.send_canvas_snapping();
        self.send_daylight();
    }

    pub(crate) fn toggle_canvas_anchors(&mut self) {
        if self.busy() {
            return;
        }
        if self.canvas_anchors {
            self.set_component(Component::Position);
        } else {
            self.canvas_anchors = true;
            self.send("canvas_tool anchors");
        }
    }

    pub(crate) fn set_component(&mut self, component: Component) {
        if self.canvas_scene() {
            if self.busy() {
                return;
            }
            self.canvas_anchors = false;
            self.send(&format!("canvas_tool {}", component.key()));
        }
        if self.busy() {
            return;
        }
        self.number_input = None;
        self.component = component;
        self.update_gizmo();
    }

    pub(crate) fn point_in_viewport(&self, point: Point<Pixels>, scale: f32) -> [f32; 2] {
        let local = point - self.view.origin;
        let scaled = |value: Pixels, length: Pixels| {
            let extent = f32::from(length);
            f32::from(value) * (extent * scale).round().min(4096.) / extent.max(1.)
        };
        [
            scaled(local.x, self.view.size.width),
            scaled(local.y, self.view.size.height),
        ]
    }

    /// Who takes the pointer in the view: the brush, the 2D view or the 3D one.
    fn pointer_target(&self) -> &'static str {
        if self.painting() {
            "cells"
        } else if self.canvas_scene() {
            "canvas"
        } else {
            "pointer"
        }
    }

    pub(crate) fn begin_pointer(&mut self, point: Point<Pixels>, scale: f32, keys: gpui::Modifiers) {
        // A view that looks through a scene camera takes no clicks, but another view does.
        if self.busy() || (self.camera_view.is_some() && self.view_index_at(point, scale) == Some(self.active_view)) {
            return;
        }
        self.number_input = None;
        if self.rename_input.take().is_some() {
            self.status.clear();
        }
        let [x, y] = self.point_in_viewport(point, scale);
        let canvas = self.canvas_scene();
        if canvas && self.properties.pending_edit.is_some() {
            return;
        }
        self.gesture_id += 1;
        let id = self.gesture_id;
        if let Some(kind) = self.placing.take() {
            let (event, parent) = if canvas {
                let Some(parent) = self.canvas_creation_parent(kind) else {
                    return;
                };
                ("canvas_place", parent)
            } else {
                let parent = self.nodes.iter().find(|row| {
                    self.selected_paths.len() == 1 && row.path == self.selection && row.inherited && row.spatial
                }).map_or(".", |row| row.path.as_str()).to_owned();
                ("place_child", parent)
            };
            let command = format!("{event} {}", serde_json::json!({"id": id, "x": x, "y": y, "parent": parent}));
            match self.send_command(&command) {
                Ok(()) => self.pending_placement = Some((id, kind, parent)),
                Err(error) => {
                    self.status = format!("Le viewport Godot est indisponible. {error}");
                    self.update_gizmo();
                }
            }
            return;
        }

        let target = self.pointer_target();
        // The brush also has gestures with ⌘.
        let held = if self.painting() { Self::drag_keys(keys) } else { u8::from(keys.shift) };
        match self.send_command(&format!("{target}_down {id} {x} {y} {held} {scale}")) {
            Ok(()) => {
                self.viewport_drag = Some(ViewportDrag {
                    id,
                    component: if self.vertex_snap.is_some() { Component::Position } else { self.component },
                    started: None,
                    ending: false,
                    modal: None,
                })
            }
            Err(error) => self.status = format!("Le viewport Godot est indisponible. {error}"),
        }
    }

    pub(crate) fn move_pointer(&mut self, point: Point<Pixels>, scale: f32, keys: gpui::Modifiers) {
        if self.canvas_scene() && self.viewport_drag.is_none() && !self.painting() && self.selected_paths.len() != 1 {
            return;
        }
        self.modal_pointer(point, scale, keys);
        let [x, y] = self.point_in_viewport(point, scale);
        let id = match &self.viewport_drag {
            Some(drag) if drag.ending => return,
            Some(drag) => drag.id,
            None => 0,
        };
        let target = self.pointer_target();
        self.send(&format!("{target}_move {id} {x} {y} {} {}", self.snap_step(keys), Self::drag_keys(keys)));
    }

    pub(crate) fn finish_pointer(&mut self, point: Option<(Point<Pixels>, f32, gpui::Modifiers, bool)>) {
        let step = point.map_or(0., |(_, _, keys, _)| self.snap_step(keys));
        let target = self.pointer_target();
        let Some(drag) = &mut self.viewport_drag else {
            return;
        };
        if drag.ending {
            return;
        }

        drag.ending = true;
        let id = drag.id;
        // A stroke or a move of the gizmo is an edit: its answer is not only a selection.
        if target != "cells" && drag.started.is_none() && drag.modal.is_none() {
            self.selecting.ended = Some((id, std::time::Instant::now()));
        }
        let command = match point {
            Some((point, scale, keys, outside)) => {
                let [x, y] = self.point_in_viewport(point, scale);
                format!("{target}_up {id} {x} {y} {step} {} {}", u8::from(outside), Self::drag_keys(keys))
            }
            None => format!("{target}_cancel {id}"),
        };
        if let Err(error) = self.send_command(&command) {
            self.viewport_drag = None;
            self.status = format!("Le viewport Godot est indisponible. {error}");
        }
    }

    pub(crate) fn restore_pose(&mut self, path: &str, pose: Pose) -> bool {
        let command = format!(
            "restore {}",
            serde_json::json!({"path": path, "position": pose.position, "basis": pose.basis, "rotation": pose.rotation, "scale": pose.scale})
        );
        self.send_pose(&command)
    }

    pub(crate) fn send_pose(&mut self, command: &str) -> bool {
        match self.send_command(command) {
            Ok(()) => {
                self.pending_pose = true;
                true
            }
            Err(error) => {
                self.status = format!("Le viewport Godot est indisponible. {error}");
                false
            }
        }
    }

    pub(crate) fn restore_group(&mut self, poses: &[NodePose]) -> bool {
        let payload = poses.iter().map(|member| {
            serde_json::json!({"path": member.path, "position": member.pose.position, "basis": member.pose.basis})
        }).collect::<Vec<_>>();
        self.send_pose(&format!("restore_group {}", serde_json::json!(payload)))
    }

    /// Keeps what a handle dragged: the text is that of the action `transform`. Godot computes
    /// some edits as a delta against the base scene: nodes of an inherited scene and editable children of an instance.
    pub(crate) fn apply_single_transform(&mut self, edit: &PendingEdit, pose: Pose, delta: Option<OverrideDelta>) -> Result<(), String> {
        let overridden = self.nodes.iter().any(|row| row.path == edit.path && (row.inherited || row.editable));
        if overridden {
            let delta = delta.ok_or("Godot n’a pas donné la surcharge de transformation.")?;
            if let Some(change) = self.document.set_node_property(
                &edit.path, "transform", delta.before.as_deref(), delta.after.as_deref(), &delta.order, None,
            )? {
                self.stage_edit(change)?;
            }
            return Ok(());
        }
        self.document.apply_transform(&edit.path, edit.component, edit.before, pose)
    }
}
