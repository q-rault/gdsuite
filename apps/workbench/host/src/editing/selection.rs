//! What is selected, while Godot has not answered yet.
//!
//! The editor knows which node a click in the tree means: it selects it at once,
//! and Godot's answer confirms it with the node's pose. Only Godot knows what a
//! click in the view hits, and which nodes a scene being loaded has. What the
//! user does meanwhile waits for that answer (`waiting.rs`).

use crate::*;
use super::waiting::Act;
use std::time::Instant;

#[derive(Default)]
pub(crate) struct Selecting {
    request: u64,
    /// The last selection sent, until Godot answers it.
    awaiting: Option<(u64, Instant)>,
    /// The last gesture ended in the view, until Godot answers it.
    pub(crate) ended: Option<(u64, Instant)>,
    /// The row of the tree under the pressed button.
    pressed: Option<Press>,
    /// The inspector must list the selection once the button is up.
    list_later: bool,
}

struct Press {
    path: String,
    /// Whether the press did all that this click does.
    done: bool,
    before: Inspected,
}

/// What the inspector shows.
#[derive(Clone)]
pub(crate) struct Inspected {
    pub(crate) path: String,
    pub(crate) paths: Arc<Vec<String>>,
    pub(crate) pose: Option<Pose>,
}

impl Selecting {
    /// A scene was loaded, or another process starts: no older answer is to come.
    pub(crate) fn answered(&mut self) {
        self.awaiting = None;
        self.ended = None;
    }

    pub(crate) fn awaiting(&self) -> bool {
        self.awaiting.is_some()
    }

    /// Whether the inspector waits for the button to be up.
    pub(crate) fn pressing(&mut self) -> bool {
        self.list_later |= self.pressed.is_some();
        self.pressed.is_some()
    }
}

/// The selection after a click on `path`, in the order Godot keeps it: the last
/// node is the main one. `known` tells whether Godot can select this node.
fn selected_after(selected: &[String], path: &str, toggle: bool, known: bool) -> Vec<String> {
    let mut paths = if toggle { selected.to_vec() } else { Vec::new() };
    if known {
        match paths.iter().position(|selected| selected == path) {
            Some(index) => {
                paths.remove(index);
            }
            None => paths.push(path.to_owned()),
        }
    }
    paths
}

impl Workbench {
    /// When the oldest selection without an answer was asked, by the tree or the view.
    pub(crate) fn selection_asked(&self) -> Option<Instant> {
        let ending = self.viewport_drag.as_ref().filter(|drag| drag.ending).map(|drag| drag.id);
        let ended = self.selecting.ended.filter(|(id, _)| Some(*id) == ending);
        self.selecting.awaiting.into_iter().chain(ended).map(|(_, at)| at).min()
    }

    pub(crate) fn select(&mut self, path: &str, toggle: bool) {
        self.select_when_known(Act::Select { path: path.to_owned(), toggle });
    }

    /// Keeps the selection if the node is in it.
    pub(crate) fn select_unless_in(&mut self, path: &str) {
        self.select_when_known(Act::SelectUnlessIn { path: path.to_owned() });
    }

    fn select_when_known(&mut self, act: Act) {
        let loading = matches!(self.revival.state, revival::State::Starting | revival::State::Loading) || self.revival.stopping();
        // A gesture in the view goes on until its button is up.
        if loading || self.viewport_drag.as_ref().is_some_and(|drag| !drag.ending) {
            return;
        }
        if self.waits() {
            self.hold(act);
        } else if let Err(error) = self.apply_selection(act) {
            self.status = error;
        }
    }

    /// The button is pressed on a row of the tree. As in Godot, a node that is not
    /// selected is at once; one of several stays among them until the release, for
    /// a drag. The inspector keeps the last node until then: the drag may end there.
    pub(crate) fn press_row(&mut self, path: &str, toggle: bool) {
        if crate::mutants::on("press-row") {
            return;
        }
        let before = self.inspected();
        self.selecting.pressed = None;
        let done = toggle || !self.waits() && !self.selected_paths.iter().any(|selected| selected == path);
        self.selecting.pressed = Some(Press { path: path.to_owned(), done, before });
        if toggle {
            self.select(path, true);
        } else {
            self.select_unless_in(path);
        }
    }

    /// The button is released on the row where it was pressed.
    pub(crate) fn click_row(&mut self, path: &str) {
        if crate::mutants::on("press-row") {
            return;
        }
        let pressed = self.selecting.pressed.take_if(|pressed| pressed.path == path);
        if pressed.is_some_and(|pressed| !pressed.done) {
            self.select(path, false);
        }
        self.release_row();
    }

    /// The button is up, wherever the pointer is.
    pub(crate) fn release_row(&mut self) {
        self.tree_dragging = false;
        self.selecting.pressed = None;
        if std::mem::take(&mut self.selecting.list_later) {
            self.request_properties();
        }
    }

    pub(crate) fn inspected(&self) -> Inspected {
        match &self.selecting.pressed {
            Some(pressed) => pressed.before.clone(),
            None => Inspected { path: self.selection.clone(), paths: self.selected_paths.clone(), pose: self.pose },
        }
    }

    /// Selects now, or tells why the selection stays as it was.
    pub(crate) fn apply_selection(&mut self, act: Act) -> Result<(), String> {
        let (path, toggle) = match act {
            Act::Select { path, toggle } => (path, toggle),
            Act::SelectUnlessIn { path } if !self.selected_paths.contains(&path) => (path, false),
            _ => return Ok(()),
        };
        let row = self.nodes.iter().find(|row| row.path == path);
        if row.is_none() && !path.is_empty() {
            return Err("Ce nœud n’est plus dans la scène.".into());
        }
        // As in the preview: a 3D scene only selects 3D nodes.
        let known = row.is_some_and(|row| row.spatial || self.canvas_scene());
        self.number_input = None;
        let request = self.selecting.request + 1;
        let command = format!("select {}", serde_json::json!({"path": path, "toggle": toggle, "select": request}));
        self.send_command(&command).map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        self.selecting.request = request;
        self.selecting.awaiting = Some((request, Instant::now()));
        let paths = selected_after(&self.selected_paths, &path, toggle, known);
        let pose = self.pose.filter(|_| paths == *self.selected_paths);
        self.set_selection(paths, pose);
        Ok(())
    }

    /// Godot's answer. `select` is the last selection it had received: an answer
    /// to an older one says nothing about the node chosen since.
    pub(crate) fn selection_answered(&mut self, paths: Vec<String>, pose: Option<Pose>, select: u64) -> bool {
        let confirms = match self.selecting.awaiting {
            Some((awaited, _)) if awaited != select => return false,
            awaiting => awaiting.is_some(),
        };
        self.selecting.awaiting = None;
        if confirms && paths == *self.selected_paths {
            self.pose = pose.filter(|_| self.selected_paths.len() == 1);
            self.update_gizmo();
        } else if !self.pending_pose && self.pending_reload.is_none() {
            self.set_selection(paths, pose);
        }
        !self.pending_pose && self.pending_reload.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_is_the_one_godot_will_answer() {
        let paths = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let both = paths(&["A", "B"]);
        assert_eq!(selected_after(&both, "C", false, true), ["C"]);
        assert_eq!(selected_after(&both, "A", false, true), ["A"]);
        assert_eq!(selected_after(&both, "C", true, true), ["A", "B", "C"]);
        assert_eq!(selected_after(&both, "A", true, true), ["B"]);
        assert!(selected_after(&both, "", false, false).is_empty());
        assert!(selected_after(&both, "Timer", false, false).is_empty());
        assert_eq!(selected_after(&both, "Timer", true, false), both);
    }
}
