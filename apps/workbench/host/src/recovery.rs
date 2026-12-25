//! Unsaved work survives a crash. While something is not saved, its texts are
//! copied every second to a file of this window, in Workbench's folder and never in
//! the project. The file goes when the work is saved or the window closes; one
//! left by a window that is gone is offered at the next launch.

use crate::*;
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PERIOD: Duration = Duration::from_secs(1);
const DAY: Duration = Duration::from_secs(24 * 3600);

/// A text not saved, and the version of the file it started from.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Text {
    /// `res://…`
    path: String,
    base: String,
    text: String,
}

/// What a tab had not saved: its scene, resource files, or both.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct SceneCopy {
    scene: String,
    text: Option<Text>,
    files: Vec<Text>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Copy {
    project: String,
    /// In seconds since 1970.
    at: u64,
    scenes: Vec<SceneCopy>,
    #[serde(default)]
    scripts: Vec<Text>,
    /// The only script that earlier versions kept.
    #[serde(default, skip_serializing)]
    script: Option<Text>,
}

impl Copy {
    fn texts(&self) -> impl Iterator<Item = &Text> {
        self.scenes.iter().flat_map(|scene| scene.text.iter().chain(&scene.files)).chain(&self.scripts).chain(&self.script)
    }

    /// Whether a text differs from its file: a copy can be left by a window that had just saved.
    fn useful(&self, root: &Path) -> bool {
        self.texts().any(|text| on_disk(root, &text.path).as_deref() != Some(text.text.as_str()))
    }

    fn names(&self) -> String {
        let mut names: Vec<&str> = self.texts().map(|text| text.path.rsplit('/').next().unwrap_or_default()).collect();
        names.sort_unstable();
        names.dedup();
        if names.len() > 3 {
            let others = names.len() - 2;
            names.truncate(2);
            return format!("{} et {others} autres fichiers", names.join(", "));
        }
        names.join(", ")
    }
}

fn on_disk(root: &Path, path: &str) -> Option<String> {
    fs::read_to_string(root.join(path.strip_prefix("res://")?)).ok()
}

/// A copy's file, locked by the window that writes it or offers it: the system
/// unlocks it when that window ends, however it ends.
struct Slot {
    path: PathBuf,
    lock: PathBuf,
    _held: fs::File,
}

impl Slot {
    fn take(path: PathBuf) -> Option<Self> {
        let lock = path.with_extension("lock");
        let held = fs::File::options().create(true).append(true).open(&lock).ok()?;
        // SAFETY: the descriptor belongs to `held`, open for the whole call.
        let taken = unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
        taken.then_some(Self { path, lock, _held: held })
    }

    fn write(&self, copy: &Copy) -> std::io::Result<()> {
        let folder = self.path.parent().expect("a copy is in a folder");
        let mut staged = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&mut staged, copy)?;
        staged.as_file().sync_all()?;
        staged.persist(&self.path)?;
        Ok(())
    }

    fn clear(&self) {
        let _ = fs::remove_file(&self.path);
    }

    fn remove(self) {
        self.clear();
        let _ = fs::remove_file(&self.lock);
    }
}

/// Removes the lock that a window without unsaved work left when it crashed.
/// The age leaves alone a window that is just opening.
fn forget_lock(lock: &Path) {
    let old = fs::metadata(lock).and_then(|data| data.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > DAY);
    let copy = lock.with_extension("json");
    if old && !copy.exists()
        && let Some(slot) = Slot::take(copy)
    {
        slot.remove();
    }
}

/// The newest copy of a project whose window is gone. The others wait for the next launch.
fn find(folder: &Path, project: &str, root: &Path) -> Option<(Slot, Copy)> {
    let mut found: Vec<(Slot, Copy)> = Vec::new();
    for path in fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()) {
        if path.extension().is_some_and(|extension| extension == "lock") {
            forget_lock(&path);
        }
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let Some(copy) = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<Copy>(&bytes).ok()) else { continue };
        if copy.project != project {
            continue;
        }
        let Some(slot) = Slot::take(path) else { continue };
        if copy.useful(root) {
            found.push((slot, copy));
        } else {
            slot.remove();
        }
    }
    found.into_iter().max_by_key(|(_, copy)| copy.at)
}

#[derive(Default)]
pub(crate) struct Recovery {
    /// This window's file, or nothing after its last write: `None` once closed.
    slot: Arc<Mutex<Option<Slot>>>,
    project: String,
    /// What the file holds, to write it again only when that changes.
    kept: u64,
    /// The same for the last write that ended.
    written: u64,
    /// The last write asked for: an older one that comes late is dropped.
    turn: Arc<AtomicU64>,
    failed: bool,
    found: Option<(Slot, Copy)>,
    /// What could not come back, by file.
    left: Vec<String>,
    changed: bool,
}

/// Where the copies are kept. Tests keep none, unless they name a folder.
fn folder(verify: bool) -> Option<PathBuf> {
    std::env::var_os("WORKBENCH_RECOVERY").map(PathBuf::from).or_else(|| {
        (!verify).then(crate::projects::support).flatten().map(|folder| folder.join("recovery"))
    })
}

impl Recovery {
    pub(crate) fn open(verify: bool, root: &Path) -> Self {
        folder(verify).map(|folder| Self::open_in(&folder, root)).unwrap_or_default()
    }

    fn open_in(folder: &Path, root: &Path) -> Self {
        if let Err(error) = fs::create_dir_all(folder) {
            eprintln!("Pas de copie de secours : {error}");
            return Self::default();
        }
        let project = root.to_string_lossy().into_owned();
        let found = find(folder, &project, root);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let slot = Slot::take(folder.join(format!("{}-{}.json", now.as_nanos(), std::process::id())));
        Self { slot: Arc::new(Mutex::new(slot)), project, found, ..Self::default() }
    }

    /// Whether work found at launch waits for the user's choice.
    pub(crate) fn offers(&self) -> bool {
        self.found.is_some()
    }

    fn write(&mut self, copy: Option<Copy>) -> impl FnOnce() -> std::io::Result<()> + Send + use<> {
        let (slot, turn) = (self.slot.clone(), self.turn.clone());
        let mine = turn.fetch_add(1, Ordering::SeqCst) + 1;
        move || {
            let slot = slot.lock().unwrap();
            let Some(slot) = slot.as_ref().filter(|_| turn.load(Ordering::SeqCst) == mine) else { return Ok(()) };
            match copy {
                Some(copy) => slot.write(&copy),
                None => {
                    slot.clear();
                    Ok(())
                }
            }
        }
    }

    /// The window closes by the user's choice: nothing is left to recover.
    pub(crate) fn close(&self) {
        if let Some(slot) = self.slot.lock().unwrap().take() {
            slot.remove();
        }
    }
}

impl Workbench {
    /// Copies what is not saved, from now on.
    pub(crate) fn keep_copies(cx: &mut Context<Self>) {
        cx.spawn(async move |entity, cx| {
            loop {
                cx.background_executor().timer(PERIOD).await;
                let Ok(write) = entity.update(cx, |this, _| this.next_copy()) else { break };
                let Some(write) = write else { continue };
                let written = cx.background_spawn(async move { write() }).await;
                let _ = entity.update(cx, |this, cx| {
                    if let Err(error) = written {
                        // Said once: the next second tries again.
                        this.recovery.kept = 0;
                        if !std::mem::replace(&mut this.recovery.failed, true) {
                            this.status = format!("Copie de secours impossible : enregistrez souvent. {error}");
                            cx.notify();
                        }
                    } else {
                        this.recovery.failed = false;
                        this.recovery.written = this.recovery.kept;
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn documents(&self) -> impl Iterator<Item = (&str, &Document)> {
        let tabs = self.tabs.entries.iter().flatten().map(|tab| (tab.scene.as_str(), &tab.document));
        std::iter::once((self.scene.as_str(), &self.document)).chain(tabs)
    }

    /// For the tests: the copy holds all that is not saved, or there is none when all is.
    pub(crate) fn copy_settled(&self, kept: bool) -> bool {
        let slot = self.recovery.slot.lock().unwrap();
        self.recovery.written == self.unsaved_state()
            && (self.recovery.written != 0) == kept
            && slot.as_ref().is_some_and(|slot| slot.path.exists() == kept)
    }

    /// What is not saved, as a number that changes with it: 0 when all is saved.
    fn unsaved_state(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let mut any = false;
        for (scene, document) in self.documents() {
            for (path, _, text) in document.unsaved() {
                (scene, path, text).hash(&mut hasher);
                any = true;
            }
        }
        for open in self.script.every().filter(|open| open.buffer.dirty()) {
            (&open.resource, open.buffer.version()).hash(&mut hasher);
            any = true;
        }
        if any { hasher.finish().max(1) } else { 0 }
    }

    /// The write that brings the copy up to date, if it is not.
    fn next_copy(&mut self) -> Option<impl FnOnce() -> std::io::Result<()> + Send + use<>> {
        let state = self.unsaved_state();
        if state == self.recovery.kept {
            return None;
        }
        self.recovery.kept = state;
        let copy = (state != 0).then(|| self.copy());
        Some(self.recovery.write(copy))
    }

    fn copy(&self) -> Copy {
        let scenes = self.documents().filter(|(_, document)| document.dirty()).map(|(scene, document)| {
            let mut copy = SceneCopy { scene: scene.to_owned(), text: None, files: Vec::new() };
            for (path, base, text) in document.unsaved() {
                let text = |path: String| Text { path, base: base.to_owned(), text: text.to_owned() };
                match path {
                    Some(path) => copy.files.push(text(path.to_owned())),
                    None => copy.text = Some(text(format!("res://{scene}"))),
                }
            }
            copy
        });
        let scripts = self.script.every().filter(|open| open.buffer.dirty() && open.resource.starts_with("res://")).map(|open| Text {
            path: open.resource.clone(),
            base: on_disk(self.files.root(), &open.resource).unwrap_or_default(),
            text: open.buffer.text(),
        });
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        Copy { project: self.recovery.project.clone(), at, scenes: scenes.collect(), scripts: scripts.collect(), script: None }
    }

    /// Brings back the work found at launch. Every text is an edit that undo
    /// takes away, over the file as it is now.
    pub(crate) fn recover(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() {
            self.status = "Attendez la fin de l’opération en cours.".into();
            return;
        }
        let Some((_, copy)) = &self.recovery.found else { return };
        let copy = copy.clone();
        let root = self.files.root().to_path_buf();
        self.recovery.left.clear();
        self.recovery.changed = copy.texts().any(|text| on_disk(&root, &text.path).is_some_and(|disk| disk != text.base));
        let mut edits = 0;
        for scene in &copy.scenes {
            match self.recover_scene(scene) {
                Ok(count) if scene.scene == self.scene => edits = count,
                Ok(_) => {}
                Err(error) => self.recovery.left.push(format!("{} : {error}", scene.scene)),
            }
        }
        for script in copy.scripts.iter().chain(&copy.script) {
            if let Err(error) = self.recover_script(script, &root, cx) {
                self.recovery.left.push(format!("{} : {error}", script.path));
            }
        }
        self.remember_tabs();
        // Other tabs may hold a file this scene shows: Godot reads everything again.
        let paths = self.selected_paths.to_vec();
        let started = self
            .stage_reload(self.document.text(), &paths, None, &self.document.files())
            .or_else(|_| self.stage_reload(self.document.text(), &[], None, &self.document.files()))
            .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Recover { edits }));
        if let Err(error) = started {
            self.cancel_reload(ReloadAction::Recover { edits });
            self.status = error;
        }
    }

    fn recover_scene(&mut self, copy: &SceneCopy) -> Result<usize, String> {
        let files: Vec<_> = copy.files.iter().map(|file| FileText { path: file.path.clone(), text: file.text.clone() }).collect();
        let text = copy.text.as_ref().map(|text| text.text.as_str());
        if copy.scene == self.scene {
            return self.document.recover(text, &files);
        }
        if let Some(tab) = self.tabs.entries.iter_mut().flatten().find(|tab| tab.scene == copy.scene) {
            return tab.document.recover(text, &files);
        }
        let mut document = if tabs::is_new_scene(&copy.scene) {
            Document::blank(self.files.root().join(&copy.scene))
        } else {
            Document::open(self.files.absolute(Path::new(&copy.scene)).map_err(|error| error.to_string())?)?
        };
        let edits = document.recover(text, &files)?;
        self.tabs.entries.push(Some(tabs::SceneTab::new(copy.scene.clone(), document)));
        Ok(edits)
    }

    fn recover_script(&mut self, copy: &Text, root: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        let path = root.join(copy.path.trim_start_matches("res://"));
        if self.script.every().any(|open| open.resource == copy.path && open.buffer.dirty()) {
            return Err("ce script a déjà d’autres modifications.".into());
        }
        self.open_script(&path, cx);
        match self.script.open.as_mut().filter(|open| open.resource == copy.path) {
            Some(open) => {
                open.buffer.replace_all(&copy.text);
                Ok(())
            }
            None => Err(self.status.clone()),
        }
    }

    /// Godot shows the work that came back: its old copy goes once the new one is written.
    pub(crate) fn recovered(&mut self) {
        if let Some(write) = self.next_copy()
            && let Err(error) = write()
        {
            self.recovery.kept = 0;
            self.status = format!("Travail récupéré, mais sa copie de secours a échoué : enregistrez-le. {error}");
            return;
        }
        if !self.recovery.left.is_empty() {
            self.status = format!("Une partie n’a pas pu revenir, sa copie est gardée. {}", self.recovery.left.join(" · "));
            self.output.stream.note(true, self.status.clone());
            self.output.stream.acknowledge();
            return;
        }
        if let Some((slot, _)) = self.recovery.found.take() {
            slot.remove();
        }
        self.status = if self.recovery.changed {
            "Travail récupéré. Un fichier a changé depuis : ⌘Z montre la version du disque.".into()
        } else {
            "Travail récupéré. Enregistrez-le avec ⌘S.".into()
        };
    }

    pub(crate) fn recovery_banner(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let (_, copy) = self.recovery.found.as_ref()?;
        let ago = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs().saturating_sub(copy.at);
        let text = format!("Workbench s’est arrêté avec un travail non enregistré : {}, {}.", copy.names(), when(ago));
        Some(
            theme::banner(text)
                .child(
                    theme::control("Récupérer", true).relative().children(self.banner_point("recover", cx)).id("recover").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.recover(cx);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    theme::control("Supprimer cette copie", false)
                        .relative()
                        .children(self.banner_point("forget", cx))
                        .id("forget-recovery")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if let Some((slot, _)) = this.recovery.found.take() {
                                    slot.remove();
                                }
                                cx.notify();
                            }),
                        ),
                ),
        )
    }
}

fn when(seconds: u64) -> String {
    match seconds {
        0..60 => "il y a moins d’une minute".into(),
        60..3600 => format!("il y a {} min", seconds / 60),
        3600..86400 => format!("il y a {} h", seconds / 3600),
        _ => format!("il y a {} j", seconds / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let (copies, root) = (folder.path().join("copies"), folder.path().join("game"));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.gd"), "saved").unwrap();
        (folder, copies, root)
    }

    fn copy(root: &Path, text: &str, at: u64) -> Copy {
        let script = Text { path: "res://a.gd".into(), base: "saved".into(), text: text.into() };
        Copy { project: root.to_string_lossy().into_owned(), at, scenes: Vec::new(), scripts: vec![script], script: None }
    }

    /// A window that ends without closing: its lock goes, its file stays.
    fn crash(copies: &Path, copy: Copy) {
        let mut window = Recovery::open_in(copies, Path::new(&copy.project));
        window.write(Some(copy))().unwrap();
    }

    /// Opens until the text is offered: a program that another test starts holds
    /// the lock of a closed copy for an instant.
    fn opened_with(copies: &Path, root: &Path, text: &str) -> Recovery {
        for _ in 0..100 {
            let recovery = Recovery::open_in(copies, root);
            if recovery.found.as_ref().is_some_and(|(_, copy)| copy.scripts[0].text == text) {
                return recovery;
            }
            drop(recovery);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the copy with « {text} » is not offered");
    }

    #[test]
    fn offers_the_copy_of_a_window_that_is_gone() {
        let (_folder, copies, root) = project();
        crash(&copies, copy(&root, "old", 1));
        crash(&copies, copy(&root, "new", 2));
        crash(&copies, copy(Path::new("/another/game"), "x", 3));
        let next = opened_with(&copies, &root, "new");
        // Another window does not offer what this one does, but the older copy.
        let _other = opened_with(&copies, &root, "old");
        drop(next);
    }

    #[test]
    fn leaves_nothing_after_saving_or_closing() {
        let (_folder, copies, root) = project();
        crash(&copies, copy(&root, "saved", 1));
        assert!(Recovery::open_in(&copies, &root).found.is_none(), "its file holds the same text");
        let mut window = Recovery::open_in(&copies, &root);
        window.write(Some(copy(&root, "new", 1)))().unwrap();
        assert!(Recovery::open_in(&copies, &root).found.is_none(), "the window is still there");
        let late = window.write(Some(copy(&root, "newer", 2)));
        window.close();
        late().unwrap();
        assert!(Recovery::open_in(&copies, &root).found.is_none());
        assert!(!fs::read_dir(&copies).unwrap().flatten().any(|entry| entry.path().extension().is_some_and(|kind| kind == "json")));
    }

    #[test]
    fn an_older_write_never_replaces_a_newer_one() {
        let (_folder, copies, root) = project();
        let mut window = Recovery::open_in(&copies, &root);
        let (first, second) = (window.write(Some(copy(&root, "first", 1))), window.write(Some(copy(&root, "second", 2))));
        second().unwrap();
        first().unwrap();
        drop(window);
        assert_eq!(Recovery::open_in(&copies, &root).found.unwrap().1.scripts[0].text, "second");
    }

    #[test]
    fn names_the_files_and_the_time() {
        let text = |path: &str| Text { path: path.into(), base: String::new(), text: String::new() };
        let scene = |files: &[&str]| SceneCopy { scene: "a.tscn".into(), text: None, files: files.iter().map(|file| text(file)).collect() };
        assert_eq!(Copy { scenes: vec![scene(&["res://m/a.tres", "res://b.tres"])], ..Copy::default() }.names(), "a.tres, b.tres");
        assert_eq!(Copy { scenes: vec![scene(&["res://a", "res://b", "res://c", "res://d"])], ..Copy::default() }.names(), "a, b et 2 autres fichiers");
        assert_eq!((when(5), when(130), when(7300)), ("il y a moins d’une minute".into(), "il y a 2 min".into(), "il y a 2 h".into()));
    }
}
