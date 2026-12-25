//! The thread that keeps gdanalyzer's view of the project: it analyzes the
//! scripts and finds the names to offer while the window keeps drawing.

use super::Workbench;
use super::buffer::Pos;
use super::complete::{self, Item, ItemKind};
use super::scene_names::{self, SceneNode, Wanted};
use super::Completion;
use futures::channel::oneshot;
use gdanalyzer::project::Project;
use gpui::Context;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

type Job = Box<dyn FnOnce(&mut Known) + Send>;

/// gdanalyzer follows a script's expressions with its calls: as much stack as
/// the main thread, and more.
const STACK: usize = 16 << 20;

/// What the thread read of the project, until told to forget it.
pub(super) struct Known {
    root: PathBuf,
    project: Option<Project>,
    /// The nodes of the saved scenes that have a script.
    scenes: Option<HashMap<String, Vec<SceneNode>>>,
}

impl Known {
    pub(super) fn project(&mut self) -> &Project {
        self.project.get_or_insert_with(|| Project::open(&self.root))
    }

    /// The project for one answer that changes it; it is read again after.
    pub(super) fn take_project(&mut self) -> Project {
        self.scenes = None;
        self.project.take().unwrap_or_else(|| Project::open(&self.root))
    }

    /// The names that fit at the cursor, or none.
    fn complete(&mut self, asked: &Request) -> Found {
        let lines = &asked.lines;
        match &asked.wanted {
            None => complete::complete(self.project(), &asked.resource, lines, asked.cursor, asked.forced),
            Some(wanted @ Wanted::Action { .. }) => {
                Some(scene_names::complete(wanted, &lines[asked.cursor.line], asked.cursor, &[], &scene_names::actions(&self.root)))
            }
            Some(wanted) => {
                let project = self.project.get_or_insert_with(|| Project::open(&self.root));
                let saved = self.scenes.get_or_insert_with(|| scene_names::saved_scenes(project));
                // The scene shown is read as it is, unsaved nodes included.
                let (shown, live) = &asked.shown;
                let others = saved.iter().filter(|(path, _)| *path != shown).map(|(_, nodes)| nodes.as_slice());
                let reached = scene_names::reached(std::iter::once(live.as_slice()).chain(others), &asked.resource);
                Some(scene_names::complete(wanted, &lines[asked.cursor.line], asked.cursor, &reached, &[]))
            }
        }
    }
}

/// Where the typed name starts, and the names that fit.
type Found = Option<(Pos, Vec<Item>)>;

struct Request {
    resource: String,
    lines: Vec<String>,
    cursor: Pos,
    forced: bool,
    wanted: Option<Wanted>,
    /// The scene shown and its nodes.
    shown: (String, Vec<SceneNode>),
}

pub(super) struct Worker(mpsc::Sender<Job>);

impl Worker {
    pub(super) fn new(root: &Path) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let root = root.to_path_buf();
        std::thread::Builder::new()
            .name("scripts".into())
            .stack_size(STACK)
            .spawn(move || {
                let mut known = Known { root, project: None, scenes: None };
                for job in queue {
                    // A script gdanalyzer fails on costs its own answer only.
                    if catch_unwind(AssertUnwindSafe(|| job(&mut known))).is_err() {
                        known.project = None;
                        known.scenes = None;
                    }
                }
            })
            .expect("a thread for the scripts");
        Self(jobs)
    }

    fn run(&self, job: impl FnOnce(&mut Known) + Send + 'static) {
        let _ = self.0.send(Box::new(job));
    }

    /// The answer of `job`; canceled when it failed.
    pub(super) fn ask<T: Send + 'static>(&self, job: impl FnOnce(&mut Known) -> T + Send + 'static) -> oneshot::Receiver<T> {
        let (answer, received) = oneshot::channel();
        self.run(move |known| {
            let _ = answer.send(job(known));
        });
        received
    }
}

/// The completion list the thread was asked for.
pub(super) struct Asked {
    path: PathBuf,
    version: u64,
    cursor: Pos,
    found: mpsc::Receiver<Found>,
}

impl Workbench {
    pub(super) fn script_worker(&mut self) -> &Worker {
        self.script.worker.get_or_insert_with(|| Worker::new(self.files.root()))
    }

    /// The project changed on disk: scripts are read again for the next analysis.
    pub(crate) fn reopen_script_project(&mut self) {
        self.classes.stale = true;
        if let Some(worker) = &self.script.worker {
            worker.run(|known| {
                known.project = None;
                known.scenes = None;
            });
        }
    }

    /// The global classes the preview does not know. On this thread: a script can
    /// need more stack than a background task has.
    pub(crate) fn look_for_classes(&mut self) -> oneshot::Receiver<Option<crate::classes::Change>> {
        let (preview, known) = (self.preview.clone(), self.classes.known.clone());
        self.script_worker().ask(move |_| crate::classes::refresh(&preview, &known))
    }

    /// A scene was saved: the completion reads the scenes again.
    pub(crate) fn reopen_script_scenes(&mut self) {
        if let Some(worker) = &self.script.worker {
            worker.run(|known| known.scenes = None);
        }
    }

    /// Asks for the names that fit at the cursor. Until they come, the list
    /// shown keeps those that still fit.
    pub(super) fn refresh_completion(&mut self, forced: bool, cx: &mut Context<Self>) {
        let Some(open) = self.script.open.as_ref().filter(|open| open.is_script()) else { return };
        let (lines, cursor) = (open.buffer.lines(), open.buffer.cursor);
        self.script.completion = self.script.completion.take().and_then(|list| list.narrowed(lines, cursor));
        let wanted = scene_names::wanted(lines, cursor);
        let live = match wanted {
            Some(Wanted::Node { .. } | Wanted::Unique { .. }) => self.nodes.iter().map(crate::SceneNode::for_completion).collect(),
            _ => Vec::new(),
        };
        if wanted.is_none() && !forced && !complete::wanted(&lines[cursor.line], cursor.col) {
            self.script.asked = None;
            return;
        }
        let request = Request {
            resource: open.resource.clone(),
            lines: lines.to_vec(),
            cursor,
            forced,
            wanted,
            shown: (format!("res://{}", self.scene), live),
        };
        let (answer, found) = mpsc::channel();
        self.script.asked = Some(Asked { path: open.path.clone(), version: open.buffer.version(), cursor, found });
        // Only the last list asked for is worth finding.
        let latest: Arc<AtomicU64> = self.script.latest.clone();
        let number = latest.fetch_add(1, Ordering::Relaxed) + 1;
        let done = self.script_worker().ask(move |known| {
            if latest.load(Ordering::Relaxed) == number {
                let _ = answer.send(known.complete(&request));
            }
        });
        cx.spawn(async move |this, cx| {
            if done.await.is_ok() {
                let _ = this.update(cx, |this, cx| {
                    if let Some(found) = this.script.asked.as_ref().and_then(|asked| asked.found.try_recv().ok()) {
                        this.show_completion(found);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Shows the list asked for, unless the text or the cursor moved since.
    fn show_completion(&mut self, found: Found) {
        let Some(asked) = self.script.asked.take() else { return };
        let Some(open) = self.script.open.as_ref() else { return };
        if open.path != asked.path || open.buffer.version() != asked.version || open.buffer.cursor != asked.cursor {
            return;
        }
        // A name already chosen with the arrows stays chosen.
        let chosen = self.script.completion.take().filter(|list| list.selected > 0).map(|list| list.items[list.selected].name.clone());
        self.script.completion = found.filter(|(_, items)| !items.is_empty()).map(|(start, items)| {
            let selected = chosen.and_then(|name| items.iter().position(|item| item.name == name)).unwrap_or(0);
            Completion { start, items, selected }
        });
    }

    /// Waits for the list asked for, in the tests.
    pub(crate) fn finish_completion(&mut self) {
        if let Some(found) = self.script.asked.as_ref().and_then(|asked| asked.found.recv().ok()) {
            self.show_completion(found);
        }
    }
}

impl Completion {
    /// The names that still fit once the word is longer or shorter.
    fn narrowed(mut self, lines: &[String], cursor: Pos) -> Option<Self> {
        if cursor.line != self.start.line || cursor.col < self.start.col {
            return None;
        }
        let typed = &lines[cursor.line][self.start.col..cursor.col];
        let lower = typed.to_lowercase();
        let chosen = self.items.get(self.selected).map(|item| item.name.clone());
        self.items.retain(|item| match item.kind {
            ItemKind::Node | ItemKind::Action => item.name.to_lowercase().contains(&lower),
            _ => item.name.starts_with(typed) && item.name != typed,
        });
        self.selected = self.items.iter().position(|item| Some(&item.name) == chosen.as_ref()).unwrap_or(0);
        (!self.items.is_empty()).then_some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_job_costs_its_answer_only() {
        let folder = tempfile::tempdir().unwrap();
        let worker = Worker::new(folder.path());
        let failed = worker.ask(|_| -> u8 { panic!("a script that breaks the analysis") });
        let next = worker.ask(|known| known.project().script_paths().len());
        assert!(futures::executor::block_on(failed).is_err());
        assert_eq!(futures::executor::block_on(next), Ok(0));
    }

    #[test]
    fn the_list_shown_follows_the_word_until_the_next_one() {
        let item = |name: &str| Item { name: name.into(), kind: ItemKind::Member, arguments: None, detail: None, insert: None };
        let list = || Completion { start: Pos::new(0, 1), items: vec![item("name"), item("normal"), item("normalize")], selected: 1 };
        let shown = |text: &str| list().narrowed(&[text.to_owned()], Pos::new(0, text.len())).map(|list| (list.items.len(), list.selected));
        assert_eq!(shown("\tn"), Some((3, 1)));
        assert_eq!(shown("\tnor"), Some((2, 0)));
        assert_eq!(shown("\tnormal"), Some((1, 0)), "what is typed whole is not offered");
        assert_eq!(shown("\tnox"), None);
        assert_eq!(shown("\tnormal."), None);
        assert_eq!(shown(""), None);
    }
}
