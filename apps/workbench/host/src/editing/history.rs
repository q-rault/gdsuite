//! Undo and redo through Godot's reloads, saving and closing.

use crate::*;
use crate::system::PathText as _;

/// What the preview shows of a scene without any node.
const EMPTY: &str = "[gd_scene format=3]\n\n[node name=\"Vide\" type=\"Node3D\"]\n";

impl Workbench {
    pub(crate) fn stage_reload(
        &self,
        text: &str,
        paths: &[String],
        expected_world: Option<Pose>,
        files: &[FileText],
    ) -> Result<(tempfile::NamedTempFile, String), String> {
        self.stage_reload_with(text, paths, expected_world, None, files)
    }

    /// Writes the scene as a snapshot, and the resource files with edits over
    /// their copies in the preview project, which Godot reads again.
    pub(crate) fn stage_reload_with(
        &self,
        text: &str,
        paths: &[String],
        expected_world: Option<Pose>,
        switch: Option<serde_json::Value>,
        files: &[FileText],
    ) -> Result<(tempfile::NamedTempFile, String), String> {
        let files = self.shared_files(files);
        for file in &files {
            let relative = file.path.strip_prefix("res://").ok_or("Chemin de ressource invalide.")?;
            fs::write(self.preview.join(relative), &file.text).map_err(|error| error.to_string())?;
        }
        // The preview has to show something: a node of its own, which is never saved.
        let text = if text.is_empty() { EMPTY } else { text };
        let directory = Path::new(&self.scene)
            .parent()
            .ok_or("Dossier de scène introuvable.")?;
        let mut snapshot = tempfile::Builder::new()
            .prefix("__workbench_scene_")
            .suffix(".tscn")
            .tempfile_in(self.preview.join(directory))
            .map_err(|error| error.to_string())?;
        snapshot
            .write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
        snapshot.flush().map_err(|error| error.to_string())?;
        let name = snapshot
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Nom de prévisualisation invalide.")?;
        let relative = directory.join(name);
        let mut payload = serde_json::json!({"file": format!("res://{}", relative.slashed()), "paths": paths,
            "resources": files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>()});
        if let Some(pose) = expected_world {
            payload["expected_world"] = serde_json::json!({"basis": pose.basis, "position": pose.position});
        }
        if let Some(switch) = switch {
            payload["switch"] = switch;
        }
        let command = format!("reload_scene {payload}");
        Ok((snapshot, command))
    }

    pub(crate) fn start_reload(
        &mut self,
        snapshot: tempfile::NamedTempFile,
        command: &str,
        action: ReloadAction,
    ) -> Result<(), String> {
        self.send_command(command)
            .map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        self.add_palette = false;
        self.placing = None;
        self.pending_reload = Some(PendingReload {
            action,
            _snapshot: snapshot,
        });
        Ok(())
    }

    pub(crate) fn history(&mut self, redo: bool) {
        self.number_input = None;
        if self.busy() {
            return;
        }
        if self.revival.state == revival::State::Stopped {
            self.history_without_preview(redo);
            return;
        }
        if let Some((_, _, operation)) = self.document.reload_history(redo) {
            if let Some(path) = self.document.history_file(redo).filter(|path| path.ends_with(".gd")).map(str::to_owned) {
                if let Err(error) = self.check_signal_script(&path) {
                    self.refuse(error);
                    return;
                }
                if !self.document.script_history_current(redo) {
                    self.refuse("Le script a changé depuis cette connexion.".into());
                    return;
                }
                self.close_signal_script(&path);
            }
            let (text, paths, _) = self.document.reload_history(redo).expect("available history");
            if let Some(Err(error)) = self.document.history_file(redo).map(|path| self.check_file_free(path)) {
                self.refuse(error);
                return;
            }
            let files = self.document.history_files(redo);
            let result = self
                .stage_reload(text, paths, None, &files)
                .and_then(|(snapshot, command)| {
                    self.start_reload(
                        snapshot,
                        &command,
                        ReloadAction::History { redo, operation },
                    )
                });
            if let Err(error) = result {
                self.refuse(error);
            }
            return;
        }
        let edit = if redo {
            self.document.redo()
        } else {
            self.document.undo()
        };
        let Some(EditKind::Transform { changes, group }) = edit.map(|edit| edit.kind) else {
            return;
        };
        let pose = |change: &TransformChange| if redo { change.after } else { change.before };
        if group {
            let poses = changes
                .into_iter()
                .map(|change| NodePose {
                    pose: pose(&change),
                    path: change.path,
                })
                .collect::<Vec<_>>();
            if self.restore_group(&poses) {
                self.pending_group_history = Some(redo);
            } else {
                self.revert_history(redo);
            }
        } else {
            let change = &changes[0];
            if !self.restore_pose(&change.path, pose(change)) {
                self.revert_history(redo);
            }
        }
    }

    /// The scripts follow a rename or a move about to be undone or redone.
    pub(crate) fn follow_rename_history(&mut self, redo: bool) {
        let (text, moves) = (self.document.text().to_owned(), self.document.renamed_by(redo));
        self.follow_paths(&text, moves, true);
    }

    pub(crate) fn revert_history(&mut self, redo: bool) {
        if redo {
            self.document.undo();
        } else {
            self.document.redo();
        }
    }

    pub(crate) fn save(&mut self) -> bool {
        if self.busy() {
            self.status =
                "Attendez la mise à jour de la transformation avant d’enregistrer.".into();
            return false;
        }
        if self.document.unwritten() {
            if self.document.is_empty() {
                self.status = "Cette scène est vide : choisissez d’abord son nœud racine.".into();
            } else {
                // The window of macOS needs the next frame.
                self.naming_scene = true;
                self.status = "Choisissez où enregistrer la nouvelle scène.".into();
            }
            return false;
        }
        let changed = self.document.changed_files();
        let gone = self.document.gone();
        let saved = self.document.save();
        let mut followed = String::new();
        if saved.is_ok() {
            if gone {
                // The preview's copy went away with the file.
                let copy = self.preview.join(&self.scene);
                let _ = copy.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&copy, self.document.text()));
                self.files.refresh();
            }
            self.follow_saved_files(&changed);
            // The completion of scripts reads the saved scenes.
            self.reopen_script_scenes();
            // The other tabs may instance this scene.
            self.mirror_scene(&self.scene, self.document.text());
            let saved = format!("res://{}", self.scene);
            self.send(&format!("changed_files {}", serde_json::json!({ "paths": [saved], "ids": [] })));
            let (scene, moves) = (self.scene.clone(), self.document.take_moved());
            followed = self.follow_in_scenes(&scene, &moves);
        }
        // A script that failed says why.
        if saved.is_ok() && !self.save_renamed_scripts() {
            return false;
        }
        self.status = match saved {
            Ok(true) if gone => "La scène avait disparu du disque : elle est recréée.".into(),
            Ok(true) => format!("Scène enregistrée.{followed}"),
            Ok(false) => "La scène est déjà enregistrée.".into(),
            Err(error) => {
                self.refuse(error);
                return false;
            }
        };
        true
    }

    /// Saves every open scene and script.
    pub(crate) fn save_all(&mut self) {
        if !self.document.is_empty() && !self.save() {
            return;
        }
        let mut saved = Vec::new();
        for index in 0..self.tabs.entries.len() {
            let Some(tab) = self.tabs.entries[index].as_mut().filter(|tab| tab.document.dirty()) else { continue };
            let files = tab.document.changed_files();
            if let Err(error) = tab.document.save() {
                let refusal = format!("{} : {error}", tab.scene);
                self.refuse(refusal);
                return;
            }
            let (scene, text) = (tab.scene.clone(), tab.document.text().to_owned());
            let moves = tab.document.take_moved();
            self.document_files_saved(&files);
            self.mirror_scene(&scene, &text);
            self.follow_in_scenes(&scene, &moves);
            saved.push(format!("res://{scene}"));
        }
        if !self.save_scripts() {
            return;
        }
        self.reopen_script_scenes();
        let status = "Toutes les scènes et tous les scripts sont enregistrés.".to_owned();
        self.status.clone_from(&status);
        if !saved.is_empty() {
            self.send(&format!("changed_files {}", serde_json::json!({ "paths": saved, "ids": [] })));
            // The scene shown may instance one of them.
            let paths = self.selected_paths.to_vec();
            let shown = self
                .stage_reload(self.document.text(), &paths, None, &self.document.files())
                .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Files { status }));
            if let Err(error) = shown {
                self.refuse(error);
            }
        }
    }

    /// Asks where to save the scene shown, with the window of macOS.
    pub(crate) fn ask_save_as(&mut self, cx: &mut Context<Self>) {
        if self.document.is_empty() {
            self.status = "Cette scène est vide : choisissez d’abord son nœud racine.".into();
            return;
        }
        let shown = if self.document.unwritten() {
            // Godot's name for the file: that of the root.
            let root = self.nodes.first().map_or("scene", |root| root.name.as_str());
            self.files.root().join(self.files.target_folder()).join(format!("{}.tscn", crate::script::snake_case(root)))
        } else {
            self.files.root().join(&self.scene)
        };
        let folder = shown.parent().unwrap_or(self.files.root());
        let name = shown.file_name().and_then(|name| name.to_str());
        let answer = cx.prompt_for_new_path(folder, name);
        cx.spawn(async move |entity, cx| {
            let Ok(Ok(Some(path))) = answer.await else { return };
            let _ = entity.update(cx, |this, cx| {
                let result = match path.strip_prefix(this.files.root()) {
                    Ok(relative) => {
                        let relative = relative.to_path_buf();
                        this.save_as(&relative)
                    },
                    Err(_) => Err("Choisissez un dossier du projet.".into()),
                };
                if let Err(error) = result {
                    this.refuse(error);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves the scene shown in another file, which its tab shows from now on.
    pub(crate) fn save_as(&mut self, relative: &Path) -> Result<(), String> {
        if self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        if relative.extension().is_none_or(|extension| extension != "tscn") {
            return Err("Le nom doit finir par .tscn.".into());
        }
        let scene = relative.slashed();
        if scene == self.scene {
            self.save();
            return Ok(());
        }
        if (0..self.tabs.entries.len()).any(|index| self.tab_scene(index) == scene) {
            return Err(format!("{scene} est ouverte dans un autre onglet."));
        }
        let folder = relative.parent().unwrap_or(Path::new(""));
        let folder = if folder.as_os_str().is_empty() { self.files.root().to_path_buf() } else { self.files.absolute(folder).map_err(|error| error.to_string())? };
        let files = self.document.changed_files();
        let uid = crate::projects::new_uid();
        self.document.save_as(folder.join(relative.file_name().ok_or("Nom de scène invalide.")?), &uid)?;
        self.follow_saved_files(&files);
        let copy = self.preview.join(relative);
        copy.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&copy, self.document.text())).map_err(|error| error.to_string())?;
        // The scripts that followed a rename belong to the scene that has it.
        for followed in self.script.with_scene.values_mut().filter(|followed| **followed == self.scene) {
            followed.clone_from(&scene);
        }
        let path = format!("res://{scene}");
        self.revival.register(&uid, &path);
        self.scene = scene;
        self.send(&format!("changed_files {}", serde_json::json!({ "paths": [path], "ids": [{ "uid": uid, "path": path }] })));
        self.files.refresh();
        self.remember_tabs();
        self.reopen_script_scenes();
        if !self.save_renamed_scripts() {
            return Ok(());
        }
        let status = format!("Scène enregistrée dans {}.", self.scene);
        let paths = self.selected_paths.to_vec();
        let (snapshot, command) = self.stage_reload(self.document.text(), &paths, None, &self.document.files())?;
        self.start_reload(snapshot, &command, ReloadAction::Files { status })
    }

    pub(crate) fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.pending_reload.is_some() {
            self.close_waits = true;
            cx.notify();
            return false;
        }
        let imports = self.imports.unapplied();
        if !self.any_dirty() && imports == 0 && self.number_input.is_none() && self.pending_edit.is_none() {
            self.recovery.close();
            return true;
        }
        if self.close_prompt {
            return false;
        }
        self.close_prompt = true;
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            "Quitter GDSuite Workbench ?",
            Some(if self.any_dirty() || imports == 0 {
                "Les modifications non enregistrées seront perdues."
            } else {
                "Des réglages d’import n’ont pas été réimportés : ils seront perdus."
            }),
            &[
                gpui::PromptButton::cancel("Continuer"),
                gpui::PromptButton::new("Quitter sans enregistrer"),
            ],
            cx,
        );
        cx.spawn_in(window, async move |entity, cx| {
            let discard = answer.await.ok() == Some(1);
            let _ = cx.update(|window, cx| {
                let _ = entity.update(cx, |this, _| this.close_prompt = false);
                if discard {
                    let _ = entity.update(cx, |this, _| this.recovery.close());
                    window.remove_window();
                }
            });
        })
        .detach();
        false
    }

    /// Closes as soon as the scene that was loading when it was asked is there.
    pub(crate) fn follow_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_waits && self.pending_reload.is_none() {
            self.close_waits = false;
            cx.defer_in(window, |this, window, cx| this.quit(window, cx));
        }
    }

    pub(crate) fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirm_close(window, cx) {
            window.remove_window();
        }
    }
}
