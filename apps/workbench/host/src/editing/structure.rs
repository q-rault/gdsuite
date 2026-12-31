//! Edits of the scene's structure: create, instance, rename, reparent, duplicate, delete.

use crate::*;
use crate::system::PathText as _;

impl Workbench {
    /// A scene dragged from Fichiers lands where it is dropped, like a placed node.
    pub(crate) fn drop_scene_file(&mut self, relative: &Path, point: Point<Pixels>, scale: f32) -> Result<(), String> {
        if self.canvas_scene() {
            return Err("Le placement d’instances 2D dans la vue n’est pas encore disponible.".into());
        }
        if self.busy() || self.camera_view.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        if relative == Path::new(&self.scene) {
            return Err("Une scène ne peut pas s’instancier elle-même.".into());
        }
        self.check_scene_saved(relative)?;
        let text = self.files.read_scene(relative).map_err(|error| format!("Impossible de lire cette scène. {error}"))?;
        let [x, y] = self.point_in_viewport(point, scale);
        self.gesture_id += 1;
        let id = self.gesture_id;
        self.send_command(&format!("place_node {id} {x} {y}")).map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        self.pending_instance = Some((id, relative.to_path_buf(), text));
        Ok(())
    }

    pub(crate) fn drop_scene_file_on_node(&mut self, relative: &Path, parent: &str) -> Result<(), String> {
        if self.busy() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        if !self.nodes.iter().any(|node| node.path == parent && node.local) {
            return Err("Impossible d’ajouter une instance à un nœud qui n’appartient pas à la scène ouverte.".into());
        }
        if relative == Path::new(&self.scene) {
            return Err("Une scène ne peut pas s’instancier elle-même.".into());
        }
        self.check_scene_saved(relative)?;
        let text = self.files.read_scene(relative).map_err(|error| format!("Impossible de lire cette scène. {error}"))?;
        self.gesture_id += 1;
        let request = self.gesture_id;
        self.send_command(&format!("instance_target {}", serde_json::json!({
            "request": request, "resource": format!("res://{}", relative.slashed()),
            "scene": format!("res://{}", self.scene), "parent": parent,
        }))).map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        self.pending_tree_instance = Some((request, relative.to_path_buf(), text, parent.into()));
        Ok(())
    }

    pub(crate) fn stage_instance(&mut self, relative: &Path, text: &str, placement: InstancePlacement<'_>) -> Result<(), String> {
        let resource = format!("res://{}", relative.slashed());
        let change = self.document.instance_scene(
            &format!("res://{}", self.scene),
            &Instanced { resource: &resource, text },
            placement,
            &self.selected_paths,
            &self.live_paths(),
        )?;
        self.stage_edit(change)
    }

    pub(crate) fn canvas_scene(&self) -> bool {
        self.nodes.first().is_some_and(|root| root.canvas)
    }

    pub(crate) fn can_edit_structure(&self) -> bool {
        !self.busy() && self.structural_editable
    }

    pub(crate) fn can_rename(&self) -> bool {
        self.can_edit_structure() && self.selected_paths.len() == 1
    }

    pub(crate) fn begin_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_rename() {
            return;
        }
        self.reveal_panel(layout::Panel::Inspector, cx);
        let name = self.selection.rsplit('/').next().unwrap_or(&self.selection);
        self.number_input = None;
        self.rename_input = Some(RenameInput {
            path: self.selection.clone(),
            text: name.into(),
            select_all: true,
        });
        self.status = "Renommer le nœud · Entrée pour valider · Échap pour annuler".into();
        window.focus(&self.focus, cx);
    }

    pub(crate) fn rename_key(&mut self, key: &gpui::Keystroke, cx: &App) -> bool {
        let Some(input) = self.rename_input.as_mut() else {
            return false;
        };
        match key.key.as_str() {
            "escape" => {
                self.rename_input = None;
                self.status = "Renommage annulé.".into();
            }
            "enter" => {
                let input = self.rename_input.take().unwrap();
                let result = self
                    .document
                    .rename(&input.path, &input.text, &self.live_paths())
                    .and_then(|change| match change {
                        Some(change) => self.stage_edit(change),
                        None => {
                            self.status.clear();
                            Ok(())
                        }
                    });
                if let Err(error) = result {
                    self.status = error;
                    self.rename_input = Some(input);
                }
            }
            "backspace" | "delete" => {
                if std::mem::take(&mut input.select_all) {
                    input.text.clear();
                } else {
                    input.text.pop();
                }
            }
            "a" if crate::keys::command(key.modifiers) => input.select_all = true,
            "v" if crate::keys::command(key.modifiers) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    input.insert(&text);
                }
            }
            _ if !key.modifiers.platform && !key.modifiers.control => {
                if let Some(text) = &key.key_char {
                    input.insert(text);
                }
            }
            _ => {}
        }
        true
    }

    pub(crate) fn live_paths(&self) -> Vec<String> {
        self.nodes.iter().map(|node| node.path.clone()).collect()
    }

    pub(crate) fn drop_scene_node(&mut self, source: &str, parent: &str) -> Result<(), String> {
        if self.busy() {
            return Ok(());
        }
        if source == "." {
            return Err("La racine de la scène ne peut pas être déplacée.".into());
        }
        if parent == source || parent.strip_prefix(source).is_some_and(|tail| tail.starts_with('/')) {
            return Err("Un nœud ne peut pas être déposé sur lui-même ou sur un de ses enfants.".into());
        }
        if !self.nodes.iter().any(|node| node.path == source && node.local && node.spatial) {
            return Err("Seuls les nœuds 3D locaux peuvent être déplacés.".into());
        }
        self.gesture_id += 1;
        let request = self.gesture_id;
        self.send_command(&format!("reparent {}", serde_json::json!({
            "request": request, "source": source, "parent": parent,
        }))).map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        self.pending_reparent = Some((request, source.into(), parent.into()));
        Ok(())
    }

    pub(crate) fn stage_edit(&mut self, change: SceneChange) -> Result<(), String> {
        self.stage_edit_with_world_pose(change, None)
    }

    pub(crate) fn stage_edit_with_world_pose(
        &mut self,
        change: SceneChange,
        expected_world: Option<Pose>,
    ) -> Result<(), String> {
        if let Some(file) = &change.file {
            self.check_file_free(&file.path)?;
        }
        let files = self.document.files_with(change.file.as_ref());
        let (snapshot, command) = self.stage_reload(&change.text, &change.after, expected_world, &files)?;
        self.start_reload(snapshot, &command, ReloadAction::Edit(change))
    }

    pub(crate) fn duplicate_selection(&mut self) {
        if self.busy() || self.selected_paths.is_empty() {
            return;
        }
        if !self.can_edit_structure() {
            self.status = "Sélectionnez des nœuds locaux autres que la racine.".into();
            return;
        }
        self.number_input = None;
        self.rename_input = None;
        let result = self
            .document
            .duplicate(&self.selected_paths, &self.live_paths())
            .and_then(|change| self.stage_edit(change));
        if let Err(error) = result {
            self.status = error;
        }
    }

    /// Keeps the selected nodes for a paste, here or in another scene.
    pub(crate) fn copy_nodes(&mut self) -> bool {
        match crate::document::Clip::new(self.document.text(), &self.selected_paths) {
            Ok(clip) => {
                self.status = match clip.count() {
                    1 => "Nœud copié.".into(),
                    count => format!("{count} nœuds copiés."),
                };
                self.clipboard = Some(clip);
                true
            }
            Err(error) => {
                self.status = error;
                false
            }
        }
    }

    pub(crate) fn cut_nodes(&mut self) {
        if !self.can_edit_structure() {
            self.status = "Sélectionnez des nœuds locaux autres que la racine.".into();
        } else if self.copy_nodes() {
            let cut = (self.scene.clone(), self.document.history_place().0);
            if let Some(clip) = &mut self.clipboard {
                clip.cut = Some(cut);
            }
            self.delete_selection();
        }
    }

    /// Pastes under the selected node, or beside it. Without a selection, under the root.
    pub(crate) fn paste_nodes(&mut self, beside: bool) {
        if self.busy() {
            return;
        }
        let Some(clip) = self.clipboard.clone() else {
            self.status = "Copiez d’abord des nœuds.".into();
            return;
        };
        let parent = match self.selected_paths.as_slice() {
            [] => ".",
            [_] if crate::mutants::on("paste-parent") => ".",
            [path] if beside => path.rsplit_once('/').map_or(".", |(parent, _)| parent),
            [path] => path,
            _ => {
                self.status = "Sélectionnez un seul nœud où coller.".into();
                return;
            }
        }
        .to_owned();
        self.number_input = None;
        self.rename_input = None;
        let scene = format!("res://{}", self.scene);
        let result = self.document.paste(&clip, &scene, &parent, &self.selected_paths, &self.live_paths()).and_then(|change| {
            self.pasting = self.moved_by_paste(&clip, &change.after);
            self.stage_edit(change)
        });
        if let Err(error) = result {
            self.pasting = None;
            self.status = error;
        }
    }

    /// Nodes cut from this scene and pasted in it moved: what names them
    /// follows, as after a drag. A second paste only copies them.
    fn moved_by_paste(&self, clip: &crate::document::Clip, pasted: &[String]) -> Option<(String, Vec<(String, String)>)> {
        let (_, place) = clip.cut.as_ref().filter(|(scene, _)| *scene == self.scene)?;
        let live = self.live_paths();
        let moved = |path: &String| !live.contains(path) && !self.document.pasted_since(*place, path);
        if !clip.roots().iter().all(moved) {
            return None;
        }
        let moves = clip.roots().iter().cloned().zip(pasted.iter().cloned()).filter(|(from, to)| from != to).collect();
        Some((clip.put_back(self.document.text(), &format!("res://{}", self.scene)), moves))
    }

    pub(crate) fn move_nodes(&mut self, up: bool) {
        if self.busy() || self.selected_paths.is_empty() {
            return;
        }
        if !self.can_edit_structure() {
            self.status = "Sélectionnez des nœuds locaux autres que la racine.".into();
            return;
        }
        let result = match self.document.reorder(&self.selected_paths, up != crate::mutants::on("order")) {
            Ok(Some(change)) => self.stage_edit(change),
            Ok(None) => Err(if up { "Ce nœud est déjà le premier de son parent." } else { "Ce nœud est déjà le dernier de son parent." }.into()),
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            self.status = error;
        }
    }

    pub(crate) fn toggle_add_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() || self.nodes.is_empty() {
            return;
        }
        self.canvas_presets = false;
        self.leave_camera_view();
        self.number_input = None;
        self.rename_input = None;
        self.placing = None;
        self.add_palette = !self.add_palette;
        if self.add_palette {
            self.reveal_panel(layout::Panel::Viewport, cx);
        }
        self.status = if self.add_palette {
            "Choisis le type du nœud à placer.".into()
        } else {
            String::new()
        };
        self.update_gizmo();
        window.focus(&self.focus, cx);
    }

    pub(crate) fn canvas_creation_parent(&mut self, kind: NodeKind) -> Option<String> {
        let parent = match self.selected_paths.as_slice() {
            [path] => path.as_str(),
            [] => ".",
            _ => {
                self.status = "Sélectionnez un seul parent pour le nouveau nœud.".into();
                return None;
            }
        };
        let Some(row) = self.nodes.iter().find(|row| row.path == parent && row.canvas && row.local) else {
            self.status = "Sélectionnez un parent 2D local.".into();
            return None;
        };
        if row.container && !kind.is_control() {
            self.status = "Choisissez un Control à ajouter dans ce conteneur.".into();
            return None;
        }
        Some(parent.to_owned())
    }

    pub(crate) fn choose_node_kind(&mut self, kind: NodeKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let canvas = self.canvas_scene();
        if canvas && self.canvas_creation_parent(kind).is_none() {
            return;
        }
        self.add_palette = false;
        self.placing = Some(kind);
        let view = if canvas { "2D" } else { "3D" };
        self.status = format!("Place {} dans la vue {view} · Échap pour annuler", kind.label());
        self.update_gizmo();
        window.focus(&self.focus, cx);
    }

    pub(crate) fn cancel_placement(&mut self) -> bool {
        let cancelled =
            self.add_palette || self.placing.is_some() || self.pending_placement.is_some();
        if cancelled {
            self.add_palette = false;
            self.placing = None;
            self.pending_placement = None;
            self.status = "Placement annulé.".into();
            self.update_gizmo();
        }
        cancelled
    }

    pub(crate) fn delete_selection(&mut self) {
        if self.busy() || self.selected_paths.is_empty() {
            return;
        }
        if !self.can_edit_structure() {
            self.status = "Sélectionnez des nœuds locaux autres que la racine.".into();
            return;
        }
        self.number_input = None;
        self.rename_input = None;
        if let Err(error) = self
            .document
            .delete(&self.selected_paths, &self.live_paths())
            .and_then(|change| self.stage_edit(change))
        {
            self.status = error;
        }
    }
}
