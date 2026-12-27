//! Files changed outside Workbench, handled as Godot does. When the window comes
//! back to the front, the preview's copy takes what changed, and assets are
//! imported again. A script without edits is read again. An open scene that is
//! newer on disk, or any file with edits, waits for a choice: reload it, or keep
//! the version open here and write it over the other.

use crate::messages::Update;
use crate::process_import::import_copy;
use crate::*;
use crate::system::PathText as _;
use std::collections::BTreeMap;
use std::time::Duration;

const POLL: Duration = Duration::from_millis(100);
/// Godot reads nothing of the scene from these.
const INERT: &[&str] = &["md", "txt", "html", "css", "cfg", "uid", "import", "translation"];

/// The size of a file, and when its content and its entry changed.
pub(crate) type Stamp = (u64, i64, i64, i64);
pub(crate) type Stamps = BTreeMap<PathBuf, Stamp>;

/// Every file of the project Godot would look at.
pub(crate) fn stamps(root: &Path) -> Stamps {
    let mut found = Stamps::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        if root.join(&folder).join(".gdignore").exists() {
            continue;
        }
        let Ok(entries) = fs::read_dir(root.join(&folder)) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') || name.to_string_lossy().starts_with("__workbench") {
                continue;
            }
            // Of the link itself: the preview's copy has no link that leads out.
            let Ok(data) = entry.metadata() else { continue };
            if data.is_dir() {
                folders.push(folder.join(name));
            } else if data.is_file() {
                let (seconds, nanoseconds, entry) = crate::system::changed(&data);
                found.insert(folder.join(name), (data.len(), seconds, nanoseconds, entry));
            }
        }
    }
    found
}

/// What another program did since the last look.
#[derive(Debug, Default, PartialEq)]
struct Changes {
    written: Vec<PathBuf>,
    removed: Vec<PathBuf>,
    /// Among them, files that were not there, or no longer are.
    listing: bool,
    project: bool,
}

/// Compares with the last look, then with the preview's copy, which already has
/// what Workbench wrote itself.
fn changes(root: &Path, preview: &Path, seen: Option<&Stamps>, now: &Stamps) -> Changes {
    let mut changes = Changes::default();
    // The first look only has files written since the copy was made.
    let copied = fs::metadata(preview).map_or(i64::MAX, |data| {
        let (seconds, _, entry) = crate::system::changed(&data);
        seconds.min(entry)
    });
    for (path, stamp) in now {
        let known = seen.map(|seen| seen.get(path));
        let moved = match known {
            Some(known) => known != Some(stamp),
            None => stamp.1 > copied,
        };
        if !moved {
            continue;
        }
        if path == Path::new("project.godot") {
            // The copy's own differs: it has no autoload.
            changes.project = known.is_some();
        } else if !same(&root.join(path), &preview.join(path)) {
            changes.listing |= !preview.join(path).exists();
            changes.written.push(path.clone());
        }
    }
    for path in seen.into_iter().flat_map(BTreeMap::keys).filter(|path| !now.contains_key(*path)) {
        if !root.join(path).exists() && preview.join(path).exists() {
            changes.listing = true;
            changes.removed.push(path.clone());
        }
    }
    changes
}

pub(crate) fn same(a: &Path, b: &Path) -> bool {
    let size = |path: &Path| fs::metadata(path).ok().map(|data| data.len());
    size(a) == size(b) && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// The preview's copy takes the changes. Whether Godot must import some.
fn mirror(root: &Path, preview: &Path, changes: &Changes) -> std::io::Result<bool> {
    let mut assets = false;
    for path in &changes.written {
        let copy = preview.join(path);
        fs::create_dir_all(copy.parent().unwrap_or(preview))?;
        match fs::copy(root.join(path), &copy) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            result => result?,
        };
        if path.extension().is_some_and(|extension| extension == "import") {
            assets = true;
            import::forget_mark(preview, path);
        }
        assets |= import::can_import(path);
    }
    for path in &changes.removed {
        let _ = fs::remove_file(preview.join(path));
    }
    Ok(assets)
}

/// The settings Godot gave the assets it had never imported go into the project,
/// as its editor writes them.
fn keep_imports(root: &Path, preview: &Path, written: &[PathBuf]) {
    for path in written.iter().filter(|path| import::can_import(path)) {
        let beside = import::beside(path);
        if !root.join(path).exists() {
            continue;
        }
        if let Some(text) = fs::read_to_string(preview.join(&beside)).ok().filter(|text| !text.contains("\nvalid=false"))
            && let Ok(mut file) = fs::File::create_new(root.join(&beside))
        {
            let _ = file.write_all(text.as_bytes());
        }
    }
}

/// An open file that is newer on disk.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Newer {
    /// From the project folder.
    pub(crate) file: String,
    /// It has edits that a reload would lose.
    pub(crate) edited: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Choice {
    Reload,
    Keep,
    Cancel,
}

#[derive(Default)]
pub(crate) struct External {
    seen: Option<Arc<Stamps>>,
    running: bool,
    /// The window came back while a look was under way.
    again: bool,
    /// The files the dialog names, and the button pressed.
    pub(crate) asked: Option<Vec<Newer>>,
    answer: Option<Choice>,
    /// A file was written as text: the open scenes may have it too.
    pub(crate) look_again: bool,
}

impl External {
    pub(crate) fn running(&self) -> bool {
        self.running
    }

    /// Whether it works on its own, without a question for the user.
    #[cfg(feature = "testing")]
    pub(crate) fn working(&self) -> bool {
        self.running && self.asked.is_none()
    }
}

impl Workbench {
    /// The window comes back to the front.
    pub(crate) fn window_returned(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A commit made elsewhere.
        self.compare.stale = true;
        // Its question is still there.
        if self.external.asked.is_none() {
            self.check_external(window, cx);
        }
    }

    /// Looks for files that other programs changed, follows them and asks about the open ones.
    pub(crate) fn check_external(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.external.running, true) {
            self.external.again = true;
            return;
        }
        cx.spawn_in(window, async move |entity, cx| {
            loop {
                let Ok(()) = Self::look(&entity, cx).await else { return };
                let again = entity.update(cx, |this, cx| {
                    cx.notify();
                    let again = std::mem::take(&mut this.external.again);
                    this.external.running = again;
                    again
                });
                if !again.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    async fn look(entity: &gpui::WeakEntity<Self>, cx: &mut gpui::AsyncWindowContext) -> gpui::Result<()> {
        let (root, preview, seen) =
            entity.update(cx, |this, _| (this.files.root().to_path_buf(), this.preview.clone(), this.external.seen.clone()))?;
        let (from, to) = (root.clone(), preview.clone());
        let look = move || {
            let now = stamps(&from);
            let changes = changes(&from, &to, seen.as_deref(), &now);
            (now, changes)
        };
        let (now, changes) = cx.background_spawn(async move { look() }).await;
        // An edit under way ends first, and nothing else imports.
        while !entity.update(cx, |this, _| this.external_idle())? {
            cx.background_executor().timer(POLL).await;
        }
        entity.update(cx, |this, _| this.external.seen = Some(Arc::new(now)))?;
        if changes != Changes::default() {
            Self::follow_changes(entity, &root, &preview, changes, cx).await?;
        }
        entity.update(cx, |this, _| this.read_unedited())?;
        let newer = entity.update(cx, |this, _| this.newer_files())?;
        if newer.is_empty() {
            return Ok(());
        }
        entity.update(cx, |this, cx| {
            this.external.asked = Some(newer.clone());
            cx.notify();
        })?;
        let choice = loop {
            if let Some(answer) = entity.update(cx, |this, _| this.external.answer.take())? {
                break answer;
            }
            cx.background_executor().timer(POLL).await;
        };
        while !entity.update(cx, |this, _| this.external_idle())? {
            cx.background_executor().timer(POLL).await;
        }
        entity.update(cx, |this, cx| {
            match choice {
                Choice::Reload => this.reload_newer(&newer),
                Choice::Keep => this.keep_open_versions(&newer),
                Choice::Cancel => this.status = "Rien n’a été rechargé. Workbench le redemandera au prochain retour dans la fenêtre.".into(),
            }
            cx.notify();
        })
    }

    /// A button of the dialog, which closes.
    fn answer_external(&mut self, choice: Choice) {
        self.external.answer = Some(choice);
        self.external.asked = None;
    }

    /// While the dialog is open, it takes every key.
    pub(crate) fn external_key(&mut self, key: &gpui::Keystroke) -> bool {
        if self.external.asked.is_none() {
            return false;
        }
        match key.key.as_str() {
            "enter" => self.answer_external(Choice::Reload),
            "escape" => self.answer_external(Choice::Cancel),
            _ => {}
        }
        true
    }

    /// Godot's dialog, over the whole window, which waits for an answer.
    pub(crate) fn external_dialog(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let files = self.external.asked.as_ref()?;
        let edited = files.iter().any(|file| file.edited);
        let palette = theme::get();
        let row = |file: &Newer| {
            div()
                .flex()
                .justify_between()
                .gap_3()
                .child(div().min_w_0().truncate().child(file.file.clone()))
                .children(file.edited.then(|| div().flex_none().text_color(rgb(palette.warning)).child("modifications non enregistrées")))
        };
        let button = |label: &'static str, main: bool, point: &'static str, choice: Choice, cx: &mut Context<Self>| {
            theme::control(label, main).relative().children(self.banner_point(point, cx)).id(point).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.answer_external(choice);
                    cx.notify();
                }),
            )
        };
        let dialog = div()
            .relative()
            .children(self.point_of("floating:newer-files".into(), cx))
            .w(px(520.))
            .max_w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(rgb(palette.chrome))
            .border_1()
            .border_color(rgb(palette.border))
            .child(self.cover(dimmed::Cover::Dialog, cx))
            .child(div().text_size(theme::text(14.)).font_weight(gpui::FontWeight::SEMIBOLD).child("Des fichiers ont été modifiés en dehors de Workbench"))
            .child("Ces fichiers sont plus récents sur le disque :")
            .child(
                div()
                    .id("external-files")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .p_2()
                    .bg(rgb(palette.field))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(files.iter().map(row)),
            )
            .child("Que voulez-vous faire ?")
            .child(div().text_size(theme::text(12.)).text_color(rgb(palette.muted)).child(if edited {
                "Recharger abandonne les modifications non enregistrées de ces fichiers. Ignorer écrit la version ouverte ici par-dessus celle du disque."
            } else {
                "Ignorer écrit la version ouverte ici par-dessus celle du disque."
            }))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("Annuler", false, "external-cancel", Choice::Cancel, cx))
                    .child(button("Ignorer les changements extérieurs", false, "external-keep", Choice::Keep, cx))
                    .child(button("Recharger depuis le disque", true, "external-reload", Choice::Reload, cx)),
            );
        Some(div().absolute().inset_0().occlude().flex().items_center().justify_center().p_4().bg(gpui::rgba(0x00000080)).child(dialog))
    }

    pub(crate) fn external_idle(&self) -> bool {
        !self.busy()
            && !self.revival.active()
            && !self.nodes.is_empty()
            && self.pending_edit.is_none()
            && self.properties.pending_edit.is_none()
            && self.number_input.is_none()
            && !self.project.waiting()
            && !self.imports.importing()
            && !self.exports.working()
    }

    async fn follow_changes(
        entity: &gpui::WeakEntity<Self>,
        root: &Path,
        preview: &Path,
        changes: Changes,
        cx: &mut gpui::AsyncWindowContext,
    ) -> gpui::Result<()> {
        let (godot, stream, events) = entity.update(cx, |this, _| {
            // Nothing else may import or move files meanwhile.
            this.imports.outside = true;
            (this.launcher.godot().to_path_buf(), this.output.stream.clone(), this.events.clone())
        })?;
        let (from, to) = (root.to_path_buf(), preview.to_path_buf());
        let files = changes.written.len() + changes.removed.len();
        let assets = changes.written.iter().any(|path| import::can_import(path));
        if assets {
            entity.update(cx, |this, cx| {
                this.status = "Importation des fichiers modifiés en dehors de Workbench…".into();
                cx.notify();
            })?;
        }
        let work = cx.background_spawn(async move {
            let imported = mirror(&from, &to, &changes).map_err(|error| format!("L’aperçu ne suit pas les fichiers modifiés. {error}")).and_then(|import| {
                if import {
                    import_copy(&godot, &to, &stream)?;
                    let _ = events.unbounded_send(Update::Output);
                    keep_imports(&from, &to, &changes.written);
                }
                Ok(())
            });
            let ids: Vec<_> = changes
                .written
                .iter()
                .filter_map(|path| Some((relocate::uid(&from, path).or_else(|| relocate::uid(&to, path))?, format!("res://{}", path.slashed()))))
                .collect();
            (changes, imported, ids)
        });
        let (changes, imported, ids) = work.await;
        let classes = entity.update(cx, |this, _| this.look_for_classes())?.await.ok().flatten();
        entity.update(cx, |this, cx| {
            this.imports.outside = false;
            if let Err(error) = imported {
                this.output.stream.note(true, error.clone());
                this.status = error;
            }
            this.show_changes(&changes, &ids, files, classes);
            cx.notify();
        })?;
        while !entity.update(cx, |this, _| this.external_idle())? {
            cx.background_executor().timer(POLL).await;
        }
        Ok(())
    }

    /// The panels and Godot take the new files, and the scene loads again with its edits.
    fn show_changes(&mut self, changes: &Changes, ids: &[(String, String)], count: usize, classes: Option<crate::classes::Change>) {
        if changes.listing {
            self.refresh_listing();
        }
        self.reopen_script_project();
        self.project.ask_again();
        self.exports.ask_again();
        self.audio.ask_again();
        self.imports.ask_again();
        self.previews.refresh();
        self.previews.forget_items();
        for (uid, path) in ids {
            self.revival.register(uid, path);
        }
        let matters = |path: &&PathBuf| !path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| INERT.contains(&extension));
        let import = Path::new("import");
        let mut paths: Vec<PathBuf> = changes.written.iter().filter(matters).cloned().collect();
        // New import settings change the file they are for.
        paths.extend(changes.written.iter().filter(|path| path.extension() == Some(import.as_os_str())).map(|path| path.with_extension("")));
        paths.sort();
        paths.dedup();
        if paths.is_empty() && !changes.removed.iter().any(|path| matters(&path)) {
            return;
        }
        // The preview that starts again reads every file.
        if let Some(classes) = classes.filter(|_| self.revival.state == crate::revival::State::Running) {
            return self.restart_for_classes(&classes, None);
        }
        self.tell_changed(&paths, ids);
        let status = match count {
            1 => "1 fichier modifié en dehors de Workbench a été repris.".to_owned(),
            count => format!("{count} fichiers modifiés en dehors de Workbench ont été repris."),
        };
        let status = if std::mem::take(&mut self.batch.announce) { self.batch.message.clone() } else { status };
        self.reload_outside(status, None);
    }

    /// The files an import added to the project: their list, their uids and who holds them.
    pub(crate) fn follow_brought(&mut self, files: &[PathBuf]) {
        let ids: Vec<_> = files.iter().filter_map(|file| Some((relocate::uid(self.files.root(), file)?, format!("res://{}", file.slashed())))).collect();
        for (uid, path) in &ids {
            self.revival.register(uid, path);
        }
        self.refresh_listing();
        self.tell_changed(files, &ids);
    }

    fn refresh_listing(&mut self) {
        let selected = self.files.selected.take();
        let directory = self.files.directory.clone();
        self.files.show(directory);
        self.files.selected = selected.filter(|name| self.files.entry_names().contains(name));
    }

    pub(crate) fn tell_changed(&mut self, paths: &[PathBuf], ids: &[(String, String)]) {
        let paths: Vec<_> = paths.iter().map(|path| format!("res://{}", path.slashed())).collect();
        let ids: Vec<_> = ids.iter().map(|(uid, path)| serde_json::json!({ "uid": uid, "path": path })).collect();
        self.send(&format!("changed_files {}", serde_json::json!({ "paths": paths, "ids": ids })));
    }

    /// Godot loads the scene again. `back` is the scene to return to if it cannot.
    fn reload_outside(&mut self, status: String, back: Option<Box<Document>>) {
        let paths = self.selected_paths.to_vec();
        self.send_outside(&paths, ReloadAction::External { status, back });
    }

    /// Also without the selection, when a node of it may be gone.
    pub(crate) fn send_outside(&mut self, paths: &[String], action: ReloadAction) {
        match self.stage_reload(self.document.text(), paths, None, &self.document.files()) {
            Ok((snapshot, command)) => {
                if let Err(error) = self.start_reload(snapshot, &command, action) {
                    self.status = error;
                }
            }
            Err(error) => {
                self.cancel_reload(action);
                self.status = error;
            }
        }
    }

    fn all_documents(&mut self) -> impl Iterator<Item = &mut Document> {
        std::iter::once(&mut self.document).chain(self.tabs.entries.iter_mut().flatten().map(|tab| &mut tab.document))
    }

    /// What has no edits takes the version of the disk without a question.
    fn read_unedited(&mut self) {
        for document in self.all_documents() {
            document.follow_disk();
        }
        for open in self.script.every_mut() {
            if let Some(text) = open.newer().filter(|text| !open.buffer.dirty() || *text == open.buffer.text()) {
                open.read_again(text);
            }
        }
    }

    /// The open files that need a choice: the scenes, and all that has edits.
    pub(crate) fn newer_files(&self) -> Vec<Newer> {
        let mut found: Vec<Newer> = Vec::new();
        let mut add = |file: &str, edited: bool| {
            let file = file.trim_start_matches("res://").to_owned();
            match found.iter_mut().find(|newer| newer.file == file) {
                Some(newer) => newer.edited |= edited,
                None => found.push(Newer { file, edited }),
            }
        };
        for (scene, document) in self.documents() {
            if document.newer_scene() {
                add(scene, document.scene_edited());
            }
            for path in document.newer_files() {
                add(path, true);
            }
        }
        for open in self.script.every().filter(|open| open.newer().is_some_and(|text| open.buffer.dirty() && text != open.buffer.text())) {
            add(&open.resource, true);
        }
        found
    }

    fn reload_newer(&mut self, asked: &[Newer]) {
        let listed = |file: &str| asked.iter().any(|newer| newer.file == file.trim_start_matches("res://"));
        let mut refused = Vec::new();
        let mut restored = Vec::new();
        let mut reopen = |scene: &str, document: &Document| -> Option<Document> {
            let newer: Vec<String> = document.newer_files().map(str::to_owned).filter(|file| listed(file)).collect();
            let reopened = if document.newer_scene() && listed(scene) {
                document.reopened()
            } else if newer.is_empty() {
                return None;
            } else {
                Ok(document.without_edits_of(&newer))
            };
            match reopened {
                Ok(reopened) => {
                    restored.extend(newer.iter().filter_map(|path| Some(FileText { path: path.clone(), text: document.disk_text(path)? })));
                    Some(reopened)
                }
                Err(error) => {
                    refused.push(format!("{scene} n’a pas été rechargée. {error}"));
                    None
                }
            }
        };
        for tab in self.tabs.entries.iter_mut().flatten() {
            if let Some(document) = reopen(&tab.scene, &tab.document) {
                *tab = tabs::SceneTab::new(tab.scene.clone(), document);
            }
        }
        let back = reopen(&self.scene, &self.document).map(|document| Box::new(std::mem::replace(&mut self.document, document)));
        self.tabs.restore.extend(restored);
        for open in self.script.every_mut().filter(|open| listed(&open.resource)) {
            if let Some(text) = open.newer() {
                open.read_again(text);
            }
        }
        let names: Vec<_> = asked.iter().map(|newer| newer.file.as_str()).collect();
        let status = if refused.is_empty() { format!("Rechargé depuis le disque : {}.", names.join(", ")) } else { refused.join(" · ") };
        self.reload_outside(status, back);
    }

    /// As Godot does: the versions open here are written over the ones of the disk.
    fn keep_open_versions(&mut self, asked: &[Newer]) {
        let listed = |file: &str| asked.iter().any(|newer| newer.file == file.trim_start_matches("res://"));
        let mut errors = Vec::new();
        let (mut files, mut scenes, mut moved) = (Vec::new(), Vec::new(), Vec::new());
        let active = std::iter::once((&self.scene, &mut self.document));
        for (scene, document) in active.chain(self.tabs.entries.iter_mut().flatten().map(|tab| (&tab.scene, &mut tab.document))) {
            let mine = document.newer_scene() && listed(scene) || document.newer_files().any(listed);
            if !mine {
                continue;
            }
            document.write_over(&listed);
            let changed = document.changed_files();
            match document.save() {
                Ok(_) => {
                    files.extend(changed);
                    moved.push((scene.clone(), document.take_moved()));
                    scenes.push((scene.clone(), document.text().to_owned()));
                }
                Err(error) => errors.push(format!("{scene} : {error}")),
            }
        }
        self.document_files_saved(&files);
        for (scene, text) in &scenes {
            self.mirror_scene(scene, text);
        }
        for (scene, moves) in moved {
            self.follow_in_scenes(&scene, &moves);
        }
        let scripts: Vec<_> = self.script.every().filter(|open| listed(&open.resource)).map(|open| open.path.clone()).collect();
        for script in scripts {
            if !self.save_script_at(&script) {
                errors.push(self.status.clone());
            }
        }
        let status = if errors.is_empty() { "Les versions ouvertes ici sont enregistrées.".to_owned() } else { errors.join(" · ") };
        let paths: Vec<_> = scenes.iter().map(|(scene, _)| PathBuf::from(scene)).collect();
        self.tell_changed(&paths, &[]);
        self.reload_outside(status, None);
    }

    /// Resource files saved with a scene: every open scene follows them.
    pub(crate) fn document_files_saved(&mut self, files: &[FileText]) {
        for document in self.all_documents() {
            for file in files {
                document.follow_saved_file(&file.path, &file.text);
            }
        }
    }

    /// The preview's copy of a saved scene, for the scenes that instance it.
    pub(crate) fn mirror_scene(&self, scene: &str, text: &str) {
        let copy = self.preview.join(scene);
        if copy.exists() {
            let _ = fs::write(copy, text);
        }
    }

    /// Before a save: whether the user has a choice to make first.
    pub(crate) fn ask_before_saving(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let edited = self.newer_files();
        if edited.is_empty() {
            return false;
        }
        self.check_external(window, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copies() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let (root, preview) = (folder.path().join("game"), folder.path().join("copy"));
        for place in [&root, &preview] {
            fs::create_dir_all(place.join("art")).unwrap();
            fs::write(place.join("project.godot"), "").unwrap();
            fs::write(place.join("a.tscn"), "one").unwrap();
            fs::write(place.join("art/b.png"), "old").unwrap();
        }
        (folder, root, preview)
    }

    #[test]
    fn finds_what_others_changed_and_not_its_own_writes() {
        let (_folder, root, preview) = copies();
        let seen = stamps(&root);
        assert_eq!(changes(&root, &preview, Some(&seen), &stamps(&root)), Changes::default());
        // Workbench writes both copies.
        fs::write(root.join("a.tscn"), "saved here").unwrap();
        fs::write(preview.join("a.tscn"), "saved here").unwrap();
        fs::write(root.join("art/b.png"), "newer").unwrap();
        fs::create_dir(root.join("new")).unwrap();
        fs::write(root.join("new/c.gd"), "").unwrap();
        fs::write(root.join("project.godot"), "changed").unwrap();
        let found = changes(&root, &preview, Some(&seen), &stamps(&root));
        assert_eq!(found, Changes { written: vec!["art/b.png".into(), "new/c.gd".into()], removed: vec![], listing: true, project: true });
        assert!(mirror(&root, &preview, &found).unwrap(), "a picture is imported");
        assert_eq!(fs::read(preview.join("art/b.png")).unwrap(), b"newer");
        let seen = stamps(&root);
        fs::remove_file(root.join("new/c.gd")).unwrap();
        let found = changes(&root, &preview, Some(&seen), &stamps(&root));
        assert_eq!(found.removed, [PathBuf::from("new/c.gd")]);
        assert!(!mirror(&root, &preview, &found).unwrap());
        assert!(!preview.join("new/c.gd").exists());
    }

    #[test]
    fn skips_what_godot_ignores() {
        let (_folder, root, _) = copies();
        for hidden in [".git", "build"] {
            fs::create_dir(root.join(hidden)).unwrap();
            fs::write(root.join(hidden).join("x.png"), "").unwrap();
        }
        fs::write(root.join("build/.gdignore"), "").unwrap();
        assert_eq!(stamps(&root).into_keys().collect::<Vec<_>>(), ["a.tscn", "art/b.png", "project.godot"].map(PathBuf::from));
    }
}
