//! Two gestures of Godot's 3D view that place the selection against the rest of the
//! scene: put it on the floor, and hold B to bring one of its vertices onto another one.
//! The preview computes the places; the moves end and undo like a gizmo drag.

use crate::transform::Component;
use crate::{ViewportDrag, Workbench};
use gpui::{Modifiers, Pixels, Point, Window};

/// What B looks for while it is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VertexSnap {
    Meshes,
    /// With ⇧.
    Collisions,
}

impl VertexSnap {
    fn with(keys: Modifiers) -> Self {
        if keys.shift { Self::Collisions } else { Self::Meshes }
    }
}

const HELP: &str = "Accrocher un sommet · glissez le point jaune vers un sommet d’un autre objet · ⇧ pour les formes de collision";

impl Workbench {
    /// Whether the active 3D view can move the selection now.
    fn can_place_selection(&self) -> bool {
        !self.canvas_scene() && !self.busy() && self.viewport_drag.is_none() && self.placing.is_none() && !self.selected_paths.is_empty()
    }

    pub(crate) fn snap_to_floor(&mut self) {
        if !self.can_place_selection() {
            self.status = "Sélectionnez un nœud 3D à poser au sol.".into();
            return;
        }
        self.gesture_id += 1;
        let id = self.gesture_id;
        match self.send_command(&format!("snap_floor {id}")) {
            // Nothing follows the pointer: the preview answers with the whole gesture.
            Ok(()) => self.viewport_drag = Some(ViewportDrag { id, component: Component::Position, started: None, ending: true, modal: None }),
            Err(error) => self.status = format!("Le viewport Godot est indisponible. {error}"),
        }
    }

    pub(crate) fn on_snap_missed(&mut self, id: u64) {
        if self.viewport_drag.as_ref().is_some_and(|drag| drag.id == id) {
            self.viewport_drag = None;
            self.status = "Aucun sol solide sous la sélection.".into();
        }
    }

    /// B is down. The mark follows the pointer until it is up again.
    pub(crate) fn hold_vertex_snap(&mut self, key: &gpui::KeyDownEvent, window: &Window) -> bool {
        let keys = key.keystroke.modifiers;
        if key.keystroke.key != "b" || keys.platform || keys.control || keys.alt {
            return false;
        }
        if self.vertex_snap.is_some() {
            return true;
        }
        if !self.can_place_selection() || !self.view.contains(&window.mouse_position()) {
            return false;
        }
        self.show_vertex_snap(Some(VertexSnap::with(keys)), window.mouse_position(), window.scale_factor());
        true
    }

    /// Letting B go leaves the drag that is under way, as in Godot.
    pub(crate) fn release_vertex_snap(&mut self, window: &Window) -> bool {
        let held = self.vertex_snap.is_some();
        if held {
            self.show_vertex_snap(None, window.mouse_position(), window.scale_factor());
        }
        held
    }

    /// ⇧ goes to the collision shapes and back.
    pub(crate) fn turn_vertex_snap(&mut self, keys: Modifiers, window: &Window) -> bool {
        let next = VertexSnap::with(keys);
        if self.vertex_snap.is_none_or(|held| held == next) {
            return false;
        }
        self.show_vertex_snap(Some(next), window.mouse_position(), window.scale_factor());
        true
    }

    fn show_vertex_snap(&mut self, held: Option<VertexSnap>, point: Point<Pixels>, scale: f32) {
        self.vertex_snap = held;
        let mode = match held {
            None => 0,
            Some(VertexSnap::Meshes) => 1,
            Some(VertexSnap::Collisions) => 2,
        };
        let [x, y] = self.point_in_viewport(point, scale);
        self.send(&format!("vertex_snap {mode} {x} {y}"));
        if held.is_some() {
            self.status = HELP.into();
        } else if self.status == HELP {
            self.status.clear();
        }
    }
}
