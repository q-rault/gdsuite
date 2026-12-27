//! A node that takes another name or parent: the scripts that reach it follow, from
//! what GDSuite finds (`gdanalyzer::rename::node`). They change in their
//! editors, opened as tabs when they were closed, and are saved with the scene.

use crate::system::PathText as _;
use super::{OpenScript, Workbench};
use gdanalyzer::rename::node::{PathEdit, apply_paths, move_node};
use gpui::Context;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A new path of a node, by a rename or a move, that the scripts have not followed yet.
pub(crate) struct Renaming {
    pub scene: String,
    /// The scene as it was, where the node has its old path.
    pub text: String,
    pub from: String,
    pub to: String,
    /// The rename was undone or redone: its doubts were already told.
    pub again: bool,
}

/// A script that follows a rename.
struct Followed {
    path: String,
    before: String,
    after: String,
    places: usize,
}

/// The script before and after a rename the user asked for: its undo gives
/// back the same text, where another rename would write `$"Name"`.
pub(crate) struct Change {
    from: String,
    to: String,
    path: String,
    before: String,
    after: String,
}

struct Answer {
    scripts: Vec<Followed>,
    doubts: Vec<String>,
    /// The scripts could not be looked into.
    failed: bool,
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

impl Workbench {
    /// The scripts have to follow these nodes, from the scene as it was.
    pub(crate) fn follow_paths(&mut self, text: &str, moves: Vec<(String, String)>, again: bool) {
        let scene = &self.scene;
        let renaming = |(from, to)| Renaming { scene: scene.clone(), text: text.to_owned(), from, to, again };
        self.script.renamed.extend(moves.into_iter().map(renaming));
    }

    /// Looks for the paths to a node that was just renamed.
    pub(crate) fn follow_node_renames(&mut self, cx: &mut Context<Self>) {
        if self.script.renaming || self.script.renamed.is_empty() {
            return;
        }
        let renaming = self.script.renamed.remove(0);
        self.script.renaming = true;
        // What is not saved counts as it is: the open scripts and scenes.
        let scripts: Vec<(String, String)> =
            self.script.every().filter(|open| open.is_script()).map(|open| (open.resource.clone(), open.buffer.text_lf())).collect();
        let scenes: Vec<(String, String)> = self
            .tabs
            .entries
            .iter()
            .flatten()
            .map(|tab| (format!("res://{}", tab.scene), tab.document.text().to_owned()))
            .chain([(format!("res://{}", renaming.scene), renaming.text.clone())])
            .collect();
        let (scene, from, to) = (format!("res://{}", renaming.scene), renaming.from.clone(), renaming.to.clone());
        let found = self.script_worker().ask(move |known| {
            // The unsaved texts are for this answer only.
            let mut project = known.take_project();
            for (path, text) in &scenes {
                project.add_text(path, text);
            }
            for (path, text) in &scripts {
                project.add_script(path, text);
            }
            let renamed = move_node(&project, &scene, &from, &to);
            let failed = renamed.is_err();
            let renamed = renamed.unwrap_or_default();
            let mut edits: BTreeMap<String, Vec<PathEdit>> = BTreeMap::new();
            for edit in renamed.edits {
                edits.entry(edit.path.clone()).or_default().push(edit);
            }
            let scripts = edits
                .into_iter()
                .filter_map(|(path, edits)| {
                    let before = project.source(&path)?;
                    let after = apply_paths(&before, &edits);
                    Some(Followed { path, before, after, places: edits.len() })
                })
                .collect();
            let line = |path: &str, line: i32| {
                let text = project.source(path).unwrap_or_default();
                text.lines().nth(line.max(1) as usize - 1).unwrap_or_default().trim().to_owned()
            };
            // The other scenes follow when this one is saved, and say then what they leave.
            let doubts = renamed.doubts.iter().filter(|doubt| !doubt.path.ends_with(".tscn")).map(|doubt| format!("{}:{} - {}", doubt.path, doubt.line, line(&doubt.path, doubt.line))).collect();
            Answer { scripts, doubts, failed }
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                this.script.renaming = false;
                if let Ok(found) = found {
                    this.change_renamed(&renaming, found);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn change_renamed(&mut self, renaming: &Renaming, mut found: Answer) {
        for script in &mut found.scripts {
            let changes = &mut self.script.renames;
            if !renaming.again {
                changes.push(Change { from: renaming.from.clone(), to: renaming.to.clone(), path: script.path.clone(), before: script.before.clone(), after: script.after.clone() });
            } else if let Some(change) = changes
                .iter()
                .rfind(|change| change.path == script.path && change.after == script.before && change.from == renaming.to && change.to == renaming.from)
            {
                script.after.clone_from(&change.before);
            }
        }
        let (mut places, mut count, mut kept) = (0, 0, Vec::new());
        for script in &found.scripts {
            match self.change_script(script) {
                Ok(path) => {
                    places += script.places;
                    count += 1;
                    self.script.with_scene.insert(path, renaming.scene.clone());
                }
                Err(error) => kept.push(error),
            }
        }
        self.remember_tabs();
        // The scene was saved while the paths were looked for.
        if renaming.scene == self.scene && !self.document.dirty() && !self.save_renamed_scripts() {
            return;
        }
        if count > 0 {
            self.status = format!(
                "{} {} dans {}. Ils s’enregistrent avec la scène.",
                self.status,
                plural(places, "chemin a suivi", "chemins ont suivi"),
                plural(count, "script", "scripts")
            );
        }
        if !found.doubts.is_empty() && !renaming.again {
            let (from, to) = (&renaming.from, &renaming.to);
            let parent = |path: &str| path.rsplit_once('/').map(|(parent, _)| parent.to_owned());
            let what = if parent(from) == parent(to) { "renommé" } else { "déplacé en" };
            for doubt in &found.doubts {
                self.output.stream.note(false, format!("WARNING: {from} {what} {to}, à vérifier : {doubt}"));
            }
            self.status.push_str(&format!(" {} à vérifier dans Sortie.", plural(found.doubts.len(), "endroit", "endroits")));
        }
        if found.failed {
            self.status.push_str(" Les chemins dans les scripts n’ont pas pu être cherchés.");
        }
        if !kept.is_empty() {
            self.status.push_str(&format!(" Laissés tels quels : {}.", kept.join(", ")));
        }
    }

    /// Changes a script in its editor; a closed one opens as a tab.
    fn change_script(&mut self, script: &Followed) -> Result<PathBuf, String> {
        let file = script.path.strip_prefix("res://").unwrap_or(&script.path);
        let path = self.files.absolute(Path::new(file)).and_then(|path| path.real()).map_err(|_| file.to_owned())?;
        if self.script.find(&path).is_none() {
            let text = std::fs::read_to_string(&path).map_err(|_| file.to_owned())?;
            let open = OpenScript::new(path.clone(), self.files.root(), text);
            self.script.add_behind(open);
        }
        let open = self.script.every_mut().find(|open| open.path == path).ok_or_else(|| file.to_owned())?;
        // It was typed in since: the paths are no longer where they were.
        if open.buffer.text_lf() != script.before.replace("\r\n", "\n") {
            return Err(file.to_owned());
        }
        open.buffer.replace_all(&script.after);
        if open.buffer.text() == open.disk {
            open.buffer.mark_saved();
        }
        Ok(path)
    }

    /// Saves the scripts that followed a rename in the scene shown.
    pub(crate) fn save_renamed_scripts(&mut self) -> bool {
        let scene = self.scene.clone();
        let paths: Vec<PathBuf> = self.script.with_scene.iter().filter(|(_, with)| **with == scene).map(|(path, _)| path.clone()).collect();
        for path in paths {
            let edited = self.script.every().any(|open| open.path == path && open.buffer.dirty());
            if edited && !self.save_script_at(&path) {
                return false;
            }
            self.script.with_scene.remove(&path);
        }
        true
    }

    /// Whether the scripts still have to follow a rename.
    pub(crate) fn following_rename(&self) -> bool {
        self.script.renaming || !self.script.renamed.is_empty()
    }
}
