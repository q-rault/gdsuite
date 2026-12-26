//! Nodes that took another name or place: when their scene is saved, the other
//! scenes that change them follow, open or not.

use crate::system::PathText as _;
use crate::document::{Scenes, follow, follow_path, write_checked};
use crate::{Workbench, relocate};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The scenes that instance `target`, or a scene that does, and itself.
fn reaching(target: &str, texts: &[(String, &str)]) -> HashSet<String> {
    let mut found = HashSet::from([target.to_owned()]);
    let mut pending = vec![format!("\"{target}\"")];
    while let Some(named) = pending.pop() {
        for (path, text) in texts {
            if !found.contains(path) && text.contains(&named) {
                found.insert(path.clone());
                pending.push(format!("\"{path}\""));
            }
        }
    }
    found
}

impl Workbench {
    /// The other scenes follow the nodes moved in `scene`, just saved. Gives
    /// what to add to the status.
    pub(crate) fn follow_in_scenes(&mut self, scene: &str, moves: &[(String, String)]) -> String {
        if moves.is_empty() {
            return String::new();
        }
        let target = format!("res://{scene}");
        let disk: HashMap<String, String> = relocate::scenes(self.files.root()).into_iter().map(|(file, text)| (format!("res://{}", file.slashed()), text)).collect();
        let open: Vec<(String, String)> = std::iter::once((&self.scene, &self.document))
            .chain(self.tabs.entries.iter().flatten().map(|tab| (&tab.scene, &tab.document)))
            .map(|(scene, document)| (format!("res://{scene}"), document.text().to_owned()))
            .collect();
        let texts: Vec<(String, &str)> = disk.iter().chain(open.iter().map(|(path, text)| (path, text))).map(|(path, text)| (path.clone(), text.as_str())).collect();
        let concerned = reaching(&target, &texts);
        // The files after each move, the first ones as they are now.
        let mut stages: Vec<Scenes> = vec![disk.into_iter().filter(|(path, _)| concerned.contains(path)).collect()];
        let mut doubts = Vec::new();
        for (from, to) in moves {
            let now = stages.last().expect("the files as they are");
            let mut next = now.clone();
            for (path, text) in now.iter().filter(|(path, _)| **path != target) {
                if let Some(followed) = follow(text, &target, from, to, now) {
                    doubts.extend(followed.doubts.iter().map(|line| format!("{from} est devenu {to}, à vérifier : {path}:{line}")));
                    next.insert(path.clone(), followed.text);
                }
            }
            stages.push(next);
        }
        let (first, last) = (&stages[0], stages.last().expect("the files as they are"));
        let (mut written, mut refused) = (Vec::new(), Vec::new());
        let mut changed: Vec<&String> = first.keys().filter(|path| first[*path] != last[*path]).collect();
        changed.sort();
        for path in changed {
            let file = path.trim_start_matches("res://");
            let result = self.files.absolute(Path::new(file)).map_err(|error| error.to_string()).and_then(|place| write_checked(&place, &first[path], &last[path], "Le fichier"));
            match result {
                Ok(()) => {
                    self.mirror_scene(file, &last[path]);
                    written.push(PathBuf::from(file));
                }
                Err(error) => refused.push(format!("{file} : {error}")),
            }
        }
        let left = |file: &str| refused.iter().any(|refused| refused.starts_with(&format!("{file} : ")));
        let active = std::iter::once((&self.scene, &mut self.document, &mut self.selection, &mut self.selected_paths));
        let hidden = self.tabs.entries.iter_mut().flatten().map(|tab| (&tab.scene, &mut tab.document, &mut tab.selection, &mut tab.selected_paths));
        for (file, document, selection, selected) in active.chain(hidden) {
            let path = format!("res://{file}");
            if path == target || !concerned.contains(&path) || left(file) {
                continue;
            }
            for (index, (from, to)) in moves.iter().enumerate() {
                let saved = stages[index].get(&path).zip(stages[index + 1].get(&path)).map(|(before, after)| (before.as_str(), after.as_str()));
                let pairs = document.follow_node(&target, from, to, &stages[index], saved);
                for node in std::iter::once(&mut *selection).chain(Arc::make_mut(selected)) {
                    if let Some(after) = follow_path(node, &pairs) {
                        *node = after;
                    }
                }
            }
        }
        if !written.is_empty() {
            self.tell_changed(&written, &[]);
        }
        for doubt in &doubts {
            self.output.stream.note(false, format!("WARNING: {doubt}"));
        }
        let mut status = match written.len() {
            0 => String::new(),
            1 => format!(" {} a suivi les nœuds renommés ou déplacés.", written[0].slashed()),
            count => format!(" {count} autres scènes ont suivi les nœuds renommés ou déplacés."),
        };
        if !doubts.is_empty() {
            status.push_str(" Des chemins sont à vérifier dans Sortie.");
        }
        if !refused.is_empty() {
            status.push_str(&format!(" Laissées telles quelles : {}.", refused.join(" · ")));
        }
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_scenes_that_hold_another_through_others() {
        let texts = [("res://a.tscn", ""), ("res://b.tscn", "path=\"res://a.tscn\""), ("res://c.tscn", "path=\"res://b.tscn\""), ("res://d.tscn", "path=\"res://aa.tscn\"")];
        let texts: Vec<(String, &str)> = texts.map(|(path, text)| (path.to_owned(), text)).into();
        assert_eq!(reaching("res://a.tscn", &texts), ["res://a.tscn", "res://b.tscn", "res://c.tscn"].map(str::to_owned).into());
    }
}
