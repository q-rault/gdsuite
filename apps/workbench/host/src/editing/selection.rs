//! What is selected, while Godot has not answered yet.
//!
//! The editor knows which node a click in the tree means: it selects it at once,
//! and Godot's answer confirms it with the node's pose. Only Godot knows what a
//! click in the view hits, and which nodes a scene being loaded has: what the
//! user does next waits for that answer, in order, and nothing else does.

use crate::*;
use std::collections::VecDeque;

type Run = Box<dyn FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>)>;

enum Act {
    Select { path: String, toggle: bool },
    /// A right click: it keeps the selection if the node is in it.
    SelectUnlessIn { path: String },
    Run { needs_pose: bool, run: Run },
}

struct Held {
    /// The scene it was asked in: it means nothing in another one.
    scene: String,
    act: Act,
}

#[derive(Default)]
pub(crate) struct Selecting {
    request: u64,
    /// The last selection sent, until Godot answers it.
    awaiting: Option<u64>,
    held: VecDeque<Held>,
}

impl Selecting {
    /// A scene was loaded, or another process starts: no older answer is to come.
    pub(crate) fn answered(&mut self) {
        self.awaiting = None;
    }

    pub(crate) fn forget(&mut self) {
        self.awaiting = None;
        self.held.clear();
    }

    pub(crate) fn settled(&self) -> bool {
        self.awaiting.is_none() && self.held.is_empty()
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
    pub(crate) fn select(&mut self, path: &str, toggle: bool) {
        self.select_when_ready(Act::Select { path: path.to_owned(), toggle });
    }

    pub(crate) fn select_unless_in(&mut self, path: &str) {
        self.select_when_ready(Act::SelectUnlessIn { path: path.to_owned() });
    }

    fn select_when_ready(&mut self, act: Act) {
        let loading = matches!(self.revival.state, revival::State::Starting | revival::State::Loading) || self.revival.stopping();
        // A gesture in the view goes on until its button is up.
        if loading || self.viewport_drag.as_ref().is_some_and(|drag| !drag.ending) {
            return;
        }
        if self.selection_blocked() || !self.selecting.held.is_empty() {
            if !matches!(act, Act::Select { toggle: true, .. }) {
                // It replaces the clicks before it that no action used.
                while self.selecting.held.back().is_some_and(|held| matches!(held.act, Act::Select { .. })) {
                    self.selecting.held.pop_back();
                }
            }
            self.hold(act);
        } else if let Err(error) = self.apply_selection(act) {
            self.status = error;
        }
    }

    /// Whether the scene or the node Godot is changing must come back first: its
    /// answer brings a selection of its own.
    fn selection_blocked(&self) -> bool {
        self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some()
    }

    fn hold(&mut self, act: Act) {
        self.selecting.held.push_back(Held { scene: self.scene.clone(), act });
    }

    /// Selects now, or tells why the selection stays as it was.
    fn apply_selection(&mut self, act: Act) -> Result<(), String> {
        let (path, toggle) = match act {
            Act::Select { path, toggle } => (path, toggle),
            Act::SelectUnlessIn { path } if self.selected_paths.contains(&path) => return Ok(()),
            Act::SelectUnlessIn { path } => (path, false),
            Act::Run { .. } => return Ok(()),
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
        self.selecting.awaiting = Some(request);
        let paths = selected_after(&self.selected_paths, &path, toggle, known);
        let pose = self.pose.filter(|_| paths == *self.selected_paths);
        self.set_selection(paths, pose);
        Ok(())
    }

    /// Godot's answer. `select` is the last selection it had received: an answer
    /// to an older one says nothing about the node chosen since.
    pub(crate) fn selection_answered(&mut self, paths: Vec<String>, pose: Option<Pose>, select: u64) -> bool {
        let confirms = match self.selecting.awaiting {
            Some(awaited) if awaited != select => return false,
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

    fn action_waits(&self, needs_pose: bool) -> bool {
        !self.selecting.held.is_empty()
            || self.viewport_drag.as_ref().is_some_and(|drag| drag.ending)
            || needs_pose && self.selecting.awaiting.is_some()
    }

    /// Runs an action on the selected nodes, once it is known which they are.
    /// `needs_pose` is for what Godot does itself with the node it has selected.
    pub(crate) fn after_selection(
        &mut self,
        needs_pose: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.action_waits(needs_pose) {
            self.hold(Act::Run { needs_pose, run: Box::new(run) });
        } else {
            run(self, window, cx);
        }
    }

    /// Does what waited for Godot's last message, up to what must wait again.
    pub(crate) fn release_held(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting.held.is_empty() {
            return;
        }
        let mut waiting = std::mem::take(&mut self.selecting.held);
        while !self.selection_blocked()
            && let Some(Held { scene, act }) = waiting.pop_front()
        {
            if scene != self.scene {
                continue;
            }
            match act {
                Act::Run { needs_pose: true, .. } if self.selecting.awaiting.is_some() => {
                    waiting.push_front(Held { scene, act });
                    break;
                }
                Act::Run { run, .. } => run(self, window, cx),
                act => {
                    if let Err(error) = self.apply_selection(act) {
                        // What follows was for this node, not for another one.
                        waiting.clear();
                        self.status = error;
                    }
                }
            }
            cx.notify();
        }
        waiting.append(&mut self.selecting.held);
        self.selecting.held = waiting;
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
