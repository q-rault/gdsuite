//! Several actions computed on a draft, then kept as one edit.

use super::{Document, SceneChange};
use crate::actions::Move;
use std::collections::BTreeMap;

impl Document {
    /// A copy to compute on: nobody sees its edits, and it has none to undo.
    pub(crate) fn draft(&self) -> Self {
        Self {
            path: self.path.clone(),
            saved: self.saved.clone(),
            text: self.text.clone(),
            undo: Vec::new(),
            redo: Vec::new(),
            files: self.files.clone().into_iter().collect::<BTreeMap<_, _>>(),
            moved: Vec::new(),
            unwritten: self.unwritten,
        }
    }

    /// Keeps the edit of several actions, with the nodes that it moved one after the other.
    pub(crate) fn commit_actions(&mut self, change: SceneChange, label: String, moves: Vec<Move>) -> Result<(), String> {
        let place = self.undo.len();
        self.commit_reload(change)?;
        if let Some(edit) = self.undo.get_mut(place) {
            edit.label = label;
            edit.moves = moves.iter().map(|one| (one.from.clone(), one.to.clone())).collect();
            edit.scenes = moves.into_iter().map(|one| one.scene).collect();
            let moves = edit.moves.clone();
            self.note_moved(moves);
        }
        Ok(())
    }

    /// The nodes that move with the next undo or redo, each with the scene that it leaves.
    pub(crate) fn moves_by(&self, redo: bool) -> Vec<Move> {
        let Some(edit) = (if redo { self.redo.last() } else { self.undo.last() }) else { return Vec::new() };
        let count = edit.moves.len();
        edit.moved(redo)
            .into_iter()
            .enumerate()
            .map(|(index, (from, to))| {
                // Undone, a node leaves the scene where the one that moved after it was.
                let scene = if redo { edit.scenes.get(index) } else { edit.scenes.get(count - index) };
                let end = if redo { &edit.previous_text } else { &edit.next_text };
                Move { from, to, scene: scene.unwrap_or(end).clone() }
            })
            .collect()
    }
}
