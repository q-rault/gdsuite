//! The messages Godot's preview sends to the editor, and what the editor does
//! with each. A handler returns `Flow::Break` to answer the message at once,
//! or `Flow::Continue` to let the running test take its next step.

use crate::*;
use std::ops::ControlFlow;

mod animation;
pub(crate) mod payload;
mod properties;
mod scene;
mod viewport;

pub(crate) type Flow = ControlFlow<Option<TestInput>>;

pub(crate) enum Update {
    Pixels,
    Output,
    Message(Box<Message>),
    Closed,
}

/// The pixels of a view that changed since the last probe, and those of them
/// on an axis of the origin or on a line of the grid.
#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct GuidesRow {
    pub(crate) changed: usize,
    pub(crate) axes: usize,
    pub(crate) lines: usize,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Message {
    InheritInfo(files::InheritInfo),
    Ready(payload::Ready),
    Placement(payload::Placement),
    InstanceTarget(payload::InstanceTarget),
    Actions(crate::actions::Answer),
    Reloaded(payload::Reloaded),
    AnimationProbe {
        time: f64,
        applied: usize,
        changed: usize,
        heard: usize,
    },
    AnimationReset(payload::AnimationReset),
    AnimationKeys(payload::AnimationKeys),
    AnimationTracks(payload::AnimationTracks),
    AnimationClip(payload::AnimationClip),
    NodeProperties(payload::NodeProperties),
    CanvasPixels { red: bool },
    ShaderChecked {
        path: String,
        version: u64,
        #[serde(default)]
        errors: Vec<script::ShaderError>,
    },
    ShaderApplied {
        path: String,
        applied: bool,
        #[serde(default)]
        errors: Vec<script::ShaderError>,
    },
    Pixels { color: [f32; 3] },
    Renderer { method: String, driver: String },
    /// The answer to a `ping`.
    Pong,
    /// The answer to a `turn` of the tests, and how many images Godot has drawn.
    Turned { turn: usize, images: u64 },
    /// The answer to `saved_scripts`.
    ScriptsRead { exports: bool },
    Guides { views: Vec<GuidesRow> },
    Places(crate::verify::placing::Places),
    ResourcePreview {
        key: String,
        #[serde(default)]
        png: Option<String>,
    },
    CanvasEnd(payload::CanvasEnd),
    ProjectList(project::ProjectList),
    ProjectEdit(project::ProjectEdit),
    AudioBuses(audio::AudioBuses),
    AudioLevels(audio::AudioLevels),
    ImportList(import::ImportList),
    ImportEdit(import::ImportEdit),
    ExportList(export::ExportList),
    ExportEdit(export::ExportEdit),
    CellsPalette(payload::CellsPalette),
    CellsEnd(payload::CellsEnd),
    CellsChosen(payload::CellsChosen),
    ChangeType(crate::tree_tools::ChangedTypes),
    ParticlesArea(crate::particles::Area),
    ParticlesMask(crate::particles::Masked),
    ParticlesConvert(crate::particles::Converted),
    TileSet(crate::tile_set::Shown),
    /// The TileSet is the one already shown.
    TileSetSame,
    TileSetEdit(payload::TileSetEdit),
    SpriteFrames(crate::sprites::Shown),
    PictureFiles(crate::sprites::PictureFiles),
    Region(crate::sprites::cutter::Told),
    NodeClasses {
        classes: Vec<crate::create_dialog::NodeClass>,
    },
    ClassInfo {
        request: u64,
        #[serde(default)]
        classes: Vec<crate::batch::ClassInfo>,
        #[serde(default)]
        error: Option<String>,
    },
    ClassValues {
        request: u64,
        #[serde(default)]
        values: Vec<crate::batch::Converted>,
        #[serde(default)]
        error: Option<String>,
    },
    Compared {
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        marks: Vec<crate::compare::Mark>,
    },
    /// An image has shown the scene that an agent proposes.
    Proposed {
        version: u64,
        error: String,
    },
    NodeResourceNew(payload::NodeResourceNew),
    NodeResourceSave(payload::NodeResourceSave),
    NodeResourceFile(payload::NodeResourceFile),
    AnimationProperties(payload::AnimationProperties),
    AnimationKey(payload::AnimationKey),
    AnimationMethods(payload::AnimationMethods),
    CameraView(payload::CameraView),
    Views(payload::Views),
    GizmoViews {
        drawn: usize,
        others: usize,
    },
    Selection(payload::Selection),
    Pose(payload::Pose),
    GizmoStart(payload::GizmoStart),
    GizmoPreview(payload::GizmoPreview),
    GizmoEnd(payload::GizmoEnd),
    HandleStart { id: u64 },
    DaylightNodes { text: String },
    HandleEnd(Box<crate::handles::HandleEnd>),
    GroupStart(payload::GroupStart),
    GroupEnd(payload::GroupEnd),
    GroupRestored(payload::GroupRestored),
    GizmoMiss(payload::GizmoMiss),
    SnapMissed {
        id: u64,
    },
    SelectionEnd(payload::SelectionEnd),
    BoxProbe(payload::BoxProbe),
    BoxDrawn,
    SelectionProbe(payload::SelectionProbe),
    GizmoProbe(payload::GizmoProbe),
    Error(payload::Error),
    /// The cameras, for a new process to take back.
    ViewState { state: String },
}


impl Workbench {
    pub(crate) fn receive(&mut self, update: Update, cx: &mut Context<Self>) -> Option<TestInput> {
        if matches!(&update, Update::Message(message) if matches!(**message, Message::Pong)) {
            let asked = self.revival.ping;
            self.find_lost_answer(asked, cx);
            if self.revival.answered(&self.status) && !self.tells_dropped() {
                self.status = "L’aperçu répond de nouveau.".into();
                cx.notify();
            }
            return None;
        }
        if let Update::Message(message) = &update
            && let Message::Turned { turn, images } = **message
        {
            (self.test.turned, self.test.images) = (turn, images);
            return None;
        }
        self.test.messages += 1;
        self.test.selection_ack = false;
        let update = self.queue_update(update)?;
        match update {
            Update::Pixels => {
                self.frames = true;
                println!("WORKBENCH FIRST FRAME");
            }
            Update::Output => self.output.stream.acknowledge(),
            Update::Closed => self.preview_closed(cx),
            Update::Message(message) => {
                let flow = match *message {
                    Message::InheritInfo(info) => self.on_inherit_info(info, cx),
                    Message::Ready(message) => self.on_ready(message, cx),
                    Message::Placement(message) if self.pending_instance.as_ref().is_some_and(|pending| pending.0 == message.id) => self.on_instance_placement(message, cx),
                    Message::InstanceTarget(message) => self.on_instance_target(message, cx),
                    Message::Placement(message) => self.on_placement(message, cx),
                    Message::Actions(answer) => self.on_actions(answer, cx),
                    Message::Reloaded(message) => self.on_reloaded(message, cx),
                    Message::AnimationProbe { time, applied, changed, heard } => {
                        self.test.heard = heard;
                        cx.notify();
                        Flow::Break(if self.modes.calls { None } else { self.verify_animation_probe(time, applied, changed) })
                    }
                    Message::AnimationReset(message) => self.on_animation_reset(message, cx),
                    Message::NodeProperties(message) => self.on_node_properties(message, cx),
                    Message::CanvasPixels { red } => {
                        self.canvas_pixels_verified = red;
                        Flow::Continue(())
                    }
                    Message::ShaderChecked { path, version, errors } => {
                        self.shader_checked(&path, version, &errors);
                        Flow::Continue(())
                    }
                    Message::ShaderApplied { path, applied, errors } => {
                        self.shader_applied(&path, applied, &errors);
                        Flow::Continue(())
                    }
                    Message::Pixels { color } => {
                        self.pixels = Some(color);
                        self.test.pixels_after = self.test.turned;
                        Flow::Continue(())
                    }
                    Message::Renderer { method, driver } => {
                        if self.verify.is_some() {
                            println!("RENDERER {method} {driver}");
                        }
                        Flow::Continue(())
                    }
                    // Taken above.
                    Message::Pong | Message::Turned { .. } => Flow::Continue(()),
                    Message::ScriptsRead { exports } => {
                        self.classes.scripts_read(exports);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::Guides { views } => {
                        self.guides_seen = Some(views);
                        Flow::Continue(())
                    }
                    Message::Places(places) => {
                        self.test.places = Some(places);
                        Flow::Continue(())
                    }
                    Message::ResourcePreview { key, png } => {
                        self.previews.received(&key, png.as_deref());
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::ProjectList(message) => {
                        self.on_project_list(message);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::ProjectEdit(message) => {
                        self.on_project_edit(message);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::AudioBuses(message) => {
                        self.on_audio_buses(message);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::AudioLevels(message) => {
                        self.audio.levels = message.levels;
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::ImportList(message) => {
                        self.on_import_list(message);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::ImportEdit(message) => {
                        self.on_import_edit(message);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::ExportList(message) => {
                        self.on_export_list(message);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::ExportEdit(message) => {
                        self.on_export_edit(message);
                        cx.notify();
                        Flow::Continue(())
                    }
                    Message::CellsPalette(message) => self.on_cells_palette(message, cx),
                    Message::CellsEnd(message) => self.on_cells_end(message, cx),
                    Message::CellsChosen(message) => self.on_cells_chosen(message),
                    Message::ChangeType(message) => self.on_changed_types(message, cx),
                    Message::ParticlesArea(message) => self.on_particles_area(message, cx),
                    Message::ParticlesMask(message) => self.on_particles_mask(message, cx),
                    Message::ParticlesConvert(message) => self.on_particles_converted(message, cx),
                    Message::NodeClasses { classes } => {
                        self.node_classes.took(classes);
                        self.resume_actions();
                        cx.notify();
                        Flow::Break(None)
                    }
                    Message::ClassInfo { request, classes, error } => {
                        self.on_class_info(request, &classes, error);
                        cx.notify();
                        Flow::Break(None)
                    }
                    Message::ClassValues { request, values, error } => {
                        self.on_class_values(request, values, error);
                        cx.notify();
                        Flow::Break(None)
                    }
                    Message::Compared { error, marks } => {
                        self.on_compared(error, marks);
                        cx.notify();
                        Flow::Break(None)
                    }
                    Message::Proposed { version, error } => {
                        self.on_proposed(version, &error);
                        cx.notify();
                        Flow::Break(None)
                    }
                    Message::TileSetSame => {
                        self.tile_sets.awaited = false;
                        Flow::Continue(())
                    }
                    Message::TileSet(message) => self.on_tile_set(message, cx),
                    Message::TileSetEdit(message) => self.on_tile_set_edit(message, cx),
                    Message::SpriteFrames(message) => self.on_sprite_frames(message, cx),
                    Message::PictureFiles(message) => self.on_picture_files(message, cx),
                    Message::Region(message) => self.on_region(message, cx),
                    Message::CanvasEnd(message) => self.on_canvas_end(message, cx),
                    Message::NodeResourceNew(message) => self.on_node_resource_new(message, cx),
                    Message::NodeResourceSave(message) => self.on_node_resource_save(message, cx),
                    Message::NodeResourceFile(message) => self.on_node_resource_file(message, cx),
                    Message::AnimationProperties(message) => self.on_animation_properties(message, cx),
                    Message::AnimationMethods(message) => self.on_animation_methods(message, cx),
                    Message::AnimationKey(message) => self.on_animation_key(message, cx),
                    Message::AnimationClip(message) => self.on_animation_clip(message, cx),
                    Message::AnimationTracks(message) => self.on_animation_tracks(message, cx),
                    Message::AnimationKeys(message) => self.on_animation_keys(message, cx),
                    Message::Views(message) => self.on_views(message, cx),
                    Message::GizmoViews { drawn, others } => {
                        assert!(self.modes.views);
                        Flow::Break(self.verify_gizmo_views(drawn, others))
                    }
                    Message::CameraView(message) => self.on_camera_view(message, cx),
                    Message::Selection(message) => self.on_selection(message, cx),
                    Message::Pose(message) => self.on_pose(message, cx),
                    Message::GizmoStart(message) => self.on_gizmo_start(message),
                    Message::GizmoPreview(message) => self.on_gizmo_preview(message),
                    Message::DaylightNodes { text } => self.on_daylight_nodes(&text, cx),
                    Message::HandleStart { id } => self.on_handle_start(id),
                    Message::HandleEnd(message) => self.on_handle_end(*message, cx),
                    Message::GizmoEnd(message) => self.on_gizmo_end(message, cx),
                    Message::GroupStart(message) => self.on_group_start(message),
                    Message::GroupEnd(message) => self.on_group_end(message),
                    Message::GroupRestored(message) => self.on_group_restored(message),
                    Message::GizmoMiss(message) => self.on_gizmo_miss(message, cx),
                    Message::SnapMissed { id } => {
                        self.on_snap_missed(id);
                        Flow::Continue(())
                    }
                    Message::SelectionEnd(message) => self.on_selection_end(message),
                    Message::BoxProbe(message) => self.on_box_probe(message),
                    Message::BoxDrawn => self.on_box_drawn(),
                    Message::SelectionProbe(message) => self.on_selection_probe(message),
                    Message::GizmoProbe(message) => self.on_gizmo_probe(message),
                    Message::Error(message) => self.on_error(message, cx),
                    Message::ViewState { state } => {
                        // While a new process loads the scene, its cameras are not the user's.
                        if !self.revival.active() {
                            self.revival.view = Some(state);
                        }
                        Flow::Break(None)
                    }
                };
                if let Flow::Break(input) = flow {
                    return input;
                }
            }
        }
        self.tell_dropped();
        self.seek_step();
        if let Some(input) = self.advance_test(cx) {
            return Some(input);
        }
        cx.notify();
        None
    }
}
