//! Godot's answers about the scene: loading, reloads, instances and errors.

use super::{Flow, payload};
use crate::*;

impl Workbench {
    pub(crate) fn on_inherit_info(&mut self, info: files::InheritInfo, cx: &mut Context<Self>) -> Flow {
        self.inherit_scene_name(info);
        cx.notify();
        if self.modes.inherited {
            assert_eq!(self.number_input.as_ref().unwrap().text, "coin.tscn");
            return Flow::Break(Some(TestInput::Properties("inherit-name")));
        }
        Flow::Continue(())
    }

    pub(crate) fn on_ready(&mut self, message: payload::Ready, cx: &mut Context<Self>) -> Flow {
        self.send_guides();
        if self.revival.active() {
            self.restore_preview();
            cx.notify();
            return Flow::Break(None);
        }
        let payload::Ready { nodes, animations } = message;
        self.animation.set_players(animations);
        println!("WORKBENCH READY {} nodes", nodes.len());
        if !self.panel_shown(Panel::Viewport) {
            println!("WORKBENCH WINDOW READY");
        }
        let first = if self.verify.is_none() {
            nodes
                .iter()
                .find(|row| {
                    row.local
                        && row.class == "MeshInstance3D"
                        && self.document.editable(&row.path, Component::Position)
                })
                .or_else(|| {
                    nodes.iter().find(|row| {
                        row.local
                            && row.spatial
                            && self.document.editable(&row.path, Component::Position)
                    })
                })
                .map(|row| row.path.clone())
        } else {
            None
        };
        self.nodes = Arc::new(nodes);
        if self.canvas_scene() {
            self.send("frame");
        }
        self.status.clear();
        if self.modes.keys {
            self.test.step = 1;
            cx.notify();
            return Flow::Break(Some(TestInput::Keys("delete")));
        }
        if self.modes.values {
            self.test.step = 1;
            cx.notify();
            return Flow::Break(Some(TestInput::Keys("pick")));
        }
        if self.modes.properties {
            // The first frame clicks ExtraFloor1 in the tree, then Godot lists its properties.
            self.test.props_next = Some(1);
        }
        if self.modes.bezier || self.modes.curves {
            // The curve is for this node. Godot confirms the selection first.
            self.test.step = 1;
            self.select("Enemy/Skeleton/RayFloor", false);
            cx.notify();
            return Flow::Break(None);
        }
        if self.modes.player {
            assert!(self.animation.players.is_empty(), "the stage starts without a player");
            self.test.step = 1;
            cx.notify();
            return Flow::Break(Some(TestInput::Keys("player-add")));
        }
        if self.modes.clips {
            self.test.step = 2;
            cx.notify();
            return Flow::Break(Some(TestInput::Keys("clip-new")));
        }
        if self.modes.tracks {
            // The new track is for this node. Godot confirms the selection first.
            self.test.step = 1;
            self.test.track_paths = self.animation_tracks_of("walk");
            self.select("Enemy/Skeleton/RayFloor", false);
            cx.notify();
            return Flow::Break(None);
        }
        if self.modes.animation {
            let walk = self
                .animation
                .players
                .iter()
                .find(|player| player.path == self.verify.as_deref().unwrap_or_default())
                .and_then(|player| player.animations.iter().find(|clip| clip.name == "walk"))
                .expect("the test player has no walk animation");
            assert!(walk.tracks.iter().any(|track| track.previewed && track.kind == "rotation"));
            self.test.step = 1;
            cx.notify();
            return Flow::Break(Some(TestInput::AnimationStart));
        }
        if let Some(path) = first {
            self.select(&path, false);
        }
        Flow::Continue(())
    }

    pub(crate) fn on_instance_placement(&mut self, message: payload::Placement, cx: &mut Context<Self>) -> Flow {
        let payload::Placement { position, .. } = message;
        let (_, relative, text) = self.pending_instance.take().unwrap();
        let result = position.ok_or_else(|| "Aucun point de placement disponible dans cette direction.".to_owned()).and_then(|position| {
            self.stage_instance(&relative, &text, InstancePlacement::Viewport(position))
        });
        if let Err(error) = result {
            assert!(self.verify.is_none(), "instancing failed: {error}");
            self.status = error;
            self.update_gizmo();
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_instance_target(&mut self, message: payload::InstanceTarget, cx: &mut Context<Self>) -> Flow {
        let payload::InstanceTarget { request, error, name } = message;
        if self.pending_tree_instance.as_ref().map(|pending| pending.0) != Some(request) {
            return Flow::Break(None);
        }
        let (_, relative, text, parent) = self.pending_tree_instance.take().unwrap();
        if self.modes.instances && relative == Path::new("cycle_outer.tscn") {
            assert!(error.as_deref().is_some_and(|error| error.contains("boucle d’instances")), "{error:?}");
            println!("INSTANCES TREE CYCLE PASS indirect dependency on the open scene refused");
            return Flow::Break(Some(TestInput::Properties("instance-tree-drop")));
        }
        let result = if let Some(error) = error {
            Err(error)
        } else if let Some(name) = name {
            self.stage_instance(&relative, &text, InstancePlacement::Tree { parent: &parent, name: &name })
        } else {
            Err("Godot n’a pas donné de nom à cette instance.".into())
        };
        if let Err(error) = result {
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_placement(&mut self, message: payload::Placement, cx: &mut Context<Self>) -> Flow {
        let payload::Placement { id, position } = message;
        let Some((request, kind, parent)) = self.pending_placement.as_ref() else {
            return Flow::Break(None);
        };
        if *request != id {
            return Flow::Break(None);
        }
        let kind = *kind;
        let parent = parent.clone();
        self.pending_placement = None;
        let Some(position) = position else {
            self.status =
                "Aucun point de placement disponible dans cette direction.".into();
            self.update_gizmo();
            cx.notify();
            return Flow::Break(None);
        };
        if self.modes.create {
            self.test.create_position =
                Some([position[0], position[1] + 0.5, position[2]]);
        }
        let live = self.live_paths();
        let result = if self.canvas_scene() {
            let managed = self.nodes.iter().any(|row| row.path == parent && row.container);
            self.document.create_canvas_node(kind, position, &self.selected_paths, &live, &parent, managed)
        } else if self.nodes.first().is_some_and(|root| root.inherited) {
            let row = self.nodes.iter().find(|row| row.path == parent).expect("placement parent is in the tree");
            let base_ids: Vec<_> = self.nodes.iter().filter(|row| row.inherited).map(|row| row.base_id).collect();
            self.document.create_inherited_child(kind, position, &self.selected_paths, &live,
                document::inherited::ChildParent {
                    path: &parent, index: row.child_count,
                    id: (parent != "." && row.base_id != -1).then_some(row.base_id),
                    base_ids: &base_ids,
                })
        } else {
            self.document.create_node(kind, position, &self.selected_paths, &live)
        }.and_then(|change| self.stage_edit(change));
        if let Err(error) = result {
            self.status = error;
            self.update_gizmo();
        }
        Flow::Continue(())
    }

    pub(crate) fn on_reparent(&mut self, message: payload::Reparent, cx: &mut Context<Self>) -> Flow {
        let payload::Reparent { request, error, before, after, world_pose, tracks } = message;
        if self.pending_reparent.as_ref().map(|pending| pending.0) != Some(request) {
            return Flow::Break(None);
        }
        let (_, source, parent) = self.pending_reparent.take().unwrap();
        let result = (|| {
            if let Some(error) = error {
                return Err(error);
            }
            let (Some(before), Some(after), Some(world_pose)) = (before, after, world_pose) else {
                return Err("Godot n’a pas fourni la transformation du nœud.".into());
            };
            let after = if crate::mutants::on("pose") { before } else { after };
            let Some(change) = self.document.reparent(
                &source, &parent, &self.live_paths(), before, after, &tracks,
            )? else {
                self.status = "Ce nœud est déjà sous ce parent.".into();
                return Ok(());
            };
            if self.modes.reparent {
                self.test.start = Some(world_pose);
            }
            self.stage_edit_with_world_pose(change, Some(world_pose))
        })();
        if let Err(error) = result {
            assert!(!self.modes.reparent, "{error}");
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_reloaded(&mut self, message: payload::Reloaded, cx: &mut Context<Self>) -> Flow {
        let payload::Reloaded { nodes, paths, pose, world_pose, camera_view, animations } = message;
        let Some(pending) = self.pending_reload.take() else {
            return Flow::Break(None);
        };
        self.selecting.answered();
        // The marks went away with the scene Godot had.
        self.compare.drawn = false;
        let visibility = matches!(&pending.action,
            ReloadAction::Edit(change) if matches!(change.operation, SceneOperation::Visibility)
        ) || matches!(&pending.action,
            ReloadAction::History { operation: SceneOperation::Visibility, .. }
        );
        match pending.action {
            ReloadAction::Edit(change) => {
                let status = match change.operation {
                    SceneOperation::Reparent => "Parent du nœud changé.".into(),
                    SceneOperation::Rename => "Nœud renommé.".into(),
                    SceneOperation::Visibility => "Visibilité locale modifiée.".into(),
                    SceneOperation::Optics | SceneOperation::Property => "Propriété modifiée.".into(),
                    SceneOperation::AnimationKeys => "Clés d’animation modifiées.".into(),
                    SceneOperation::AnimationTracks => "Pistes d’animation modifiées.".into(),
                    SceneOperation::Groups => "Groupes modifiés.".into(),
                    SceneOperation::Lock => "Verrou modifié.".into(),
                    SceneOperation::GroupChildren => "Regroupement des enfants modifié.".into(),
                    SceneOperation::Cells => "Cellules modifiées.".into(),
                    SceneOperation::Particles => "Particules modifiées.".into(),
                    SceneOperation::Tree => std::mem::take(&mut self.tree_message),
                    SceneOperation::TileSet => "TileSet modifié.".into(),
                    SceneOperation::SpriteFrames => "SpriteFrames modifié.".into(),
                    SceneOperation::Batch => self.batch.message.clone(),
                    SceneOperation::Recovery => String::new(),
                    SceneOperation::Signal => "Connexion de signal modifiée.".into(),
                    SceneOperation::AnimationClip => "Animation modifiée.".into(),
                    SceneOperation::Delete => "Sélection supprimée.".into(),
                    SceneOperation::Create => "Nœud créé.".into(),
                    SceneOperation::Order => "Ordre des nœuds modifié.".into(),
                    SceneOperation::Paste if change.after.len() == 1 => "Nœud collé.".into(),
                    SceneOperation::Paste => format!("{} nœuds collés.", change.after.len()),
                    SceneOperation::Duplicate if change.after.len() == 1 => {
                        "Nœud dupliqué.".into()
                    }
                    SceneOperation::Duplicate => {
                        format!("{} nœuds dupliqués.", change.after.len())
                    }
                };
                let pasting = self.pasting.take().filter(|_| matches!(change.operation, SceneOperation::Paste));
                let before = self.document.text().to_owned();
                let renamed = matches!(change.operation, SceneOperation::Rename | SceneOperation::Reparent);
                if let Err(error) = self.document.commit_reload(change) {
                    self.status = error;
                    cx.notify();
                    return Flow::Break(None);
                }
                if renamed {
                    // The last undo gives the paths back.
                    let back = self.document.renamed_by(false).into_iter().rev().map(|(to, from)| (from, to)).collect();
                    self.follow_paths(&before, back, false);
                } else if let Some((before, moves)) = pasting {
                    self.document.pasted_from(moves.clone());
                    self.follow_paths(&before, moves, false);
                }
                self.status = status;
            }
            ReloadAction::History { redo, operation } => {
                self.follow_rename_history(redo);
                if redo {
                    self.document.redo();
                } else {
                    self.document.undo();
                }
                self.status = match (operation, redo) {
                    (SceneOperation::Order, true) => "Ordre des nœuds rétabli.",
                    (SceneOperation::Order, false) => "Changement d’ordre annulé.",
                    (SceneOperation::Paste, true) => "Collage rétabli.",
                    (SceneOperation::Paste, false) => "Collage annulé.",
                    (SceneOperation::Duplicate, true) => "Duplication rétablie.",
                    (SceneOperation::Duplicate, false) => "Duplication annulée.",
                    (SceneOperation::Reparent, true) => "Changement de parent rétabli.",
                    (SceneOperation::Reparent, false) => "Changement de parent annulé.",
                    (SceneOperation::Rename, true) => "Renommage rétabli.",
                    (SceneOperation::Rename, false) => "Renommage annulé.",
                    (SceneOperation::Delete, true) => "Suppression rétablie.",
                    (SceneOperation::Delete, false) => "Suppression annulée.",
                    (SceneOperation::Create, true) => "Création rétablie.",
                    (SceneOperation::Create, false) => "Création annulée.",
                    (SceneOperation::Visibility, true) => "Modification de visibilité rétablie.",
                    (SceneOperation::Visibility, false) => "Modification de visibilité annulée.",
                    (SceneOperation::Optics | SceneOperation::Property, true) => "Modification de propriété rétablie.",
                    (SceneOperation::Optics | SceneOperation::Property, false) => "Modification de propriété annulée.",
                    (SceneOperation::AnimationKeys, true) => "Modification des clés rétablie.",
                    (SceneOperation::AnimationKeys, false) => "Modification des clés annulée.",
                    (SceneOperation::AnimationTracks, true) => "Modification des pistes rétablie.",
                    (SceneOperation::AnimationTracks, false) => "Modification des pistes annulée.",
                    (SceneOperation::Groups, true) => "Modification des groupes rétablie.",
                    (SceneOperation::Groups, false) => "Modification des groupes annulée.",
                    (SceneOperation::Lock, true) => "Modification du verrou rétablie.",
                    (SceneOperation::Lock, false) => "Modification du verrou annulée.",
                    (SceneOperation::GroupChildren, true) => "Regroupement des enfants rétabli.",
                    (SceneOperation::GroupChildren, false) => "Regroupement des enfants annulé.",
                    (SceneOperation::Batch, _) => self.batch.message.as_str(),
                    (SceneOperation::SpriteFrames, true) => "Modification du SpriteFrames rétablie.",
                    (SceneOperation::SpriteFrames, false) => "Modification du SpriteFrames annulée.",
                    (SceneOperation::TileSet, true) => "Modification du TileSet rétablie.",
                    (SceneOperation::TileSet, false) => "Modification du TileSet annulée.",
                    (SceneOperation::Tree, true) => "Modification de l’arbre rétablie.",
                    (SceneOperation::Tree, false) => "Modification de l’arbre annulée.",
                    (SceneOperation::Particles, true) => "Modification des particules rétablie.",
                    (SceneOperation::Particles, false) => "Modification des particules annulée.",
                    (SceneOperation::Cells, true) => "Cellules rétablies.",
                    (SceneOperation::Cells, false) => "Modification des cellules annulée.",
                    (SceneOperation::Recovery, true) => "Travail récupéré rétabli.",
                    (SceneOperation::Recovery, false) => "Récupération annulée : version du disque.",
                    (SceneOperation::Signal, true) => "Modification du signal rétablie.",
                    (SceneOperation::Signal, false) => "Modification du signal annulée.",
                    (SceneOperation::AnimationClip, true) => "Modification de l’animation rétablie.",
                    (SceneOperation::AnimationClip, false) => "Modification de l’animation annulée.",
                }
                .into();
            }
            ReloadAction::Switch { .. } => {
                self.status = if self.document.unwritten() { "Nouvelle scène : choisissez son nœud racine.".into() } else { format!("{} affichée.", self.scene) };
                self.finish_switch();
            }
            ReloadAction::Files { status } => self.status = status,
            ReloadAction::External { status, .. } => self.status = status,
            ReloadAction::Restore => self.preview_restored(),
            ReloadAction::Recover { .. } => self.recovered(),
            ReloadAction::Refresh => self.status = "Onglet fermé : ses fichiers de ressource reprennent leur version enregistrée.".into(),
        }
        self.tabs.restore.clear();
        self.camera_view = camera_view;
        // An empty scene shows none: the preview has a node of its own there.
        self.nodes = Arc::new(if self.document.is_empty() { Vec::new() } else { nodes });
        if self.canvas_scene() {
            let tool = if self.canvas_anchors { "anchors" } else { self.component.key() };
            self.send(&format!("canvas_tool {tool}"));
        }
        self.animation.set_players(animations);
        if let Some(name) = self.animation.pending_clip.take() {
            self.animation.open_clip(&name);
        }
        self.reselect_keys();
        if let Some(track) = self.animation.retrack.take() {
            let count = self.animation.current().map_or(0, |(_, clip)| clip.tracks.len());
            self.animation.track = None;
            if let Some(track) = usize::try_from(track).ok().filter(|track| *track < count) {
                self.animation.show_track(track);
            }
        }
        self.set_selection(paths, pose);
        if let Some(time) = self.animation.resume.take() {
            self.animation_pose(time);
        }
        if visibility && self.verify.is_some() && !self.modes.editable && matches!(self.test.step, 11 | 12) {
            let visible = self.nodes.iter().find(|row| row.path == self.selection).and_then(|row| row.visible);
            assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1"]);
            assert_eq!(visible, Some(self.test.step == 12));
            self.test.step += 1;
            if self.test.step == 12 {
                assert!(self.document.dirty());
                self.history(false);
            } else {
                assert!(!self.document.dirty());
                println!("INSPECTOR VISIBILITY PASS preview and undo preserved selection");
            }
        }
        if self.modes.optics {
            cx.notify();
            return Flow::Break(self.verify_optics_reload());
        }
        if self.modes.signals {
            return Flow::Break(Some(TestInput::Signals));
        }
        if self.modes.script {
            cx.notify();
            return Flow::Break(verify::script::next(self));
        }
        if self.modes.keys {
            cx.notify();
            return Flow::Break(self.verify_keys_reload());
        }
        if self.modes.values {
            cx.notify();
            return Flow::Break(self.verify_values_reload());
        }
        if self.modes.tracks {
            cx.notify();
            return Flow::Break(self.verify_tracks_reload());
        }
        if self.modes.clips {
            cx.notify();
            return Flow::Break(self.verify_clips_reload());
        }
        if self.modes.player {
            cx.notify();
            return Flow::Break(self.verify_player_reload());
        }
        if self.modes.inherited {
            if self.scene == "coin/workbench_inherited.tscn" {
                assert_eq!(self.tabs.entries.len(), 2);
                assert!(self.nodes.iter().any(|row| row.path == "Circle" && row.inherited));
                self.test.step = 10;
                println!("INHERITED PASS override, revert, undo, redo, transform and creation");
                cx.notify();
                return Flow::Break(None);
            }
            self.test.props_next = Some(self.test.step as u8 + 1);
            cx.notify();
            return Flow::Break(None);
        }
        if self.modes.resources || self.modes.instances {
            cx.notify();
            return Flow::Break(self.verify_resources_reload());
        }
        if self.modes.tabs {
            cx.notify();
            return Flow::Break(self.verify_tabs_reload());
        }
        if self.modes.level {
            cx.notify();
            return Flow::Break(self.verify_level_reload());
        }
        if self.modes.collections {
            cx.notify();
            return Flow::Break(self.verify_collections_reload());
        }
        if self.modes.assets {
            cx.notify();
            return Flow::Break(self.verify_assets_reload());
        }
        if self.modes.editable {
            cx.notify();
            return Flow::Break(self.verify_editable_reload());
        }
        if self.modes.properties {
            cx.notify();
            return Flow::Break(self.verify_properties_reload());
        }
        if self.modes.bezier {
            cx.notify();
            return Flow::Break(self.verify_bezier_reload());
        }
        if self.modes.curves {
            cx.notify();
            return Flow::Break(self.verify_curves_reload());
        }
        if self.modes.create {
            cx.notify();
            return Flow::Break(self.verify_create_reload());
        }
        if self.modes.delete {
            cx.notify();
            return Flow::Break(self.verify_delete_reload());
        }
        if self.modes.reparent {
            cx.notify();
            return Flow::Break(self.verify_reparent_reload(world_pose.expect("global transform missing")));
        }
        if self.modes.rename {
            cx.notify();
            return Flow::Break(self.verify_rename_reload());
        }
        if self.modes.duplicate {
            cx.notify();
            return Flow::Break(self.verify_duplicate_reload());
        }
        Flow::Continue(())
    }

    pub(crate) fn on_views(&mut self, message: payload::Views, cx: &mut Context<Self>) -> Flow {
        let payload::Views { views, active, camera_view } = message;
        self.views = views;
        self.active_view = active;
        // The camera preview belongs to the active view.
        if self.camera_view != camera_view {
            self.camera_view = camera_view;
            self.update_gizmo();
        }
        cx.notify();
        if self.modes.views {
            return Flow::Break(self.verify_views_message());
        }
        Flow::Continue(())
    }

    pub(crate) fn on_camera_view(&mut self, message: payload::CameraView, cx: &mut Context<Self>) -> Flow {
        let payload::CameraView { path } = message;
        self.camera_view = path;
        self.number_input = None;
        self.last_pointer = None;
        self.update_gizmo();
        if self.modes.views {
            cx.notify();
            return Flow::Break(self.verify_views_camera());
        }
        if self.modes.optics && self.test.step == 8 {
            assert_eq!(self.camera_view.as_deref(), Some("OpticsCamera"));
            cx.notify();
            return Flow::Break(Some(TestInput::Optic(Property::Fov, Some("60"))));
        }
        if self.modes.optics && self.test.step == 13 {
            assert!(self.camera_view.is_none());
            self.test.step = 14;
            println!("OPTICS PASS light and camera persisted after preview and undo");
        }
        Flow::Continue(())
    }

    pub(crate) fn on_error(&mut self, message: payload::Error, cx: &mut Context<Self>) -> Flow {
        let payload::Error { message } = message;
        if self.modes.session {
            self.test.errors.push(message.clone());
        }
        // What waits was meant for the scene this would have given.
        self.waiting.clear();
        if self.pending_placement.take().is_some() || self.pending_reload.is_some() {
            self.update_gizmo();
        }
        self.pending_instance = None;
        self.pending_tree_instance = None;
        if let Some(pending) = self.pending_reload.take() {
            if matches!(pending.action, ReloadAction::Restore) && !self.selected_paths.is_empty() {
                // The selection may be what is missing: the scene alone, then.
                self.selected_paths = Arc::default();
                self.selection.clear();
                self.restore_preview();
                return Flow::Break(None);
            }
            if matches!(pending.action, ReloadAction::External { .. }) && !self.selected_paths.is_empty() {
                self.selected_paths = Arc::default();
                self.selection.clear();
                self.send_outside(&[], pending.action);
                return Flow::Break(None);
            }
            self.cancel_reload(pending.action);
        }
        self.pending_reparent = None;
        if let Some(redo) = self.pending_group_history.take() {
            self.revert_history(redo);
        }
        self.pending_pose = false;
        self.pending_edit = None;
        if self.verify.is_some() && !self.modes.session {
            panic!("{message}");
        }
        self.output.stream.note(true, message.clone());
        self.output.stream.acknowledge();
        if self.revival.active() {
            self.preview_failed(&message);
            return Flow::Continue(());
        }
        self.status = message;
        if self.nodes.is_empty() {
            self.reveal_panel(Panel::Output, cx);
            println!("WORKBENCH WINDOW READY");
        }
        Flow::Continue(())
    }
}
