//! The end-to-end tests: `platformer.sh` opens the editor with a mode and a
//! node, and the editor drives itself through the mode's steps.

use crate::*;

pub(crate) mod canvas;
pub(crate) mod cells;
pub(crate) mod cells_edit;
pub(crate) mod particles;
pub(crate) mod resize;
pub(crate) mod sprites;
pub(crate) mod tree_tools;
pub(crate) mod tile_set;
pub(crate) mod compare;
pub(crate) mod batch;
pub(crate) mod interface;
pub(crate) mod grid;
pub(crate) mod groups;
pub(crate) mod handles;
pub(crate) mod comfort;
pub(crate) mod daylight;
pub(crate) mod layers;
pub(crate) mod magnet;
pub(crate) mod perspective;
pub(crate) mod calls;
pub(crate) mod crash;
pub(crate) mod files;
pub(crate) mod debugger;
pub(crate) mod export;
pub(crate) mod external;
pub(crate) mod late;
pub(crate) mod import;
pub(crate) mod model;
pub(crate) mod project;
pub(crate) mod editable;
pub(crate) mod materials;
pub(crate) mod new_resource;
pub(crate) mod sliders;
pub(crate) mod previews;
pub(crate) mod profiles;
pub(crate) mod script;
pub(crate) mod scripts;
pub(crate) mod classes;
pub(crate) mod daily;
pub(crate) mod audio;
pub(crate) mod shader;
pub(crate) mod canvas_edit;
pub(crate) mod follow;
pub(crate) mod file_places;
pub(crate) mod presets;
pub(crate) mod docking;
pub(crate) mod new_scene;
pub(crate) mod placing;
pub(crate) mod script_editor;
pub(crate) mod shader_editor;
pub(crate) mod start;
mod input;
mod probes;
mod steps;
mod reload;
mod viewport;

pub(crate) use input::*;

/// Which end-to-end test runs. Some tests turn on several flags.
#[derive(Clone, Copy, Default)]
pub(crate) struct Modes {
    pub(crate) gizmo: bool,
    pub(crate) snap: bool,
    pub(crate) global: bool,
    pub(crate) planes: bool,
    pub(crate) selection: bool,
    pub(crate) group: bool,
    pub(crate) box_selection: bool,
    pub(crate) duplicate: bool,
    pub(crate) rename: bool,
    pub(crate) reparent: bool,
    pub(crate) delete: bool,
    pub(crate) create: bool,
    pub(crate) optics: bool,
    pub(crate) animation: bool,
    pub(crate) keys: bool,
    pub(crate) values: bool,
    pub(crate) tracks: bool,
    pub(crate) clips: bool,
    pub(crate) player: bool,
    pub(crate) bezier: bool,
    pub(crate) curves: bool,
    pub(crate) properties: bool,
    /// The properties test, on embedded resources.
    pub(crate) resources: bool,
    /// The properties test, on a new instance and its overrides.
    pub(crate) instances: bool,
    pub(crate) inherited: bool,
    pub(crate) tabs: bool,
    /// The end-of-L2 test: a small level built with the interface.
    pub(crate) level: bool,
    /// The properties test, on node paths and arrays.
    pub(crate) collections: bool,
    /// The properties test, on resource files of the project.
    pub(crate) assets: bool,
    pub(crate) editable: bool,
    pub(crate) views: bool,
    pub(crate) modal: bool,
    pub(crate) modal_group: bool,
    pub(crate) profiles: bool,
    pub(crate) script: bool,
    pub(crate) signals: bool,
    pub(crate) launch: bool,
    pub(crate) canvas: bool,
    pub(crate) shader: bool,
    /// The buses of the project and their effects.
    pub(crate) audio: bool,
    pub(crate) canvas_edit: bool,
    pub(crate) follow: bool,
    pub(crate) file_places: bool,
    /// The Zones, Duo, Documents and Autour de l’objet interfaces.
    pub(crate) presets: bool,
    pub(crate) docking: bool,
    pub(crate) new_scene: bool,
    pub(crate) placing: bool,
    /// The shaders' own editor, in Godot's interface.
    pub(crate) script_editor: bool,
    pub(crate) shader_editor: bool,
    pub(crate) previews: bool,
    /// Shader parameters, a new shader, a gradient and a curve.
    pub(crate) materials: bool,
    /// New resources in slots that accept many classes.
    pub(crate) new_resource: bool,
    /// Numbers dragged, the color picker and the defaults.
    pub(crate) sliders: bool,
    /// The cells of a TileMapLayer and of a GridMap.
    pub(crate) cells: bool,
    /// A TileSet, its terrains and collisions, then a terrain on the map.
    pub(crate) tile_set: bool,
    /// Classes, names, branches and the root of the tree.
    pub(crate) tree: bool,
    /// The handles around the nodes of the 2D view.
    pub(crate) resize: bool,
    /// The tools of 2D particles.
    pub(crate) particles: bool,
    /// Cells selected, moved and pasted.
    pub(crate) cells_edit: bool,
    /// The animations of a sprite, made from images.
    pub(crate) sprites: bool,
    /// The region of a texture, drawn on its image.
    pub(crate) region: bool,
    /// The open scene next to its versions in Git.
    pub(crate) compare: bool,
    /// A value written in the nodes of several scenes.
    pub(crate) batch: bool,
    /// The Godot interface, with its own controls and shortcuts.
    pub(crate) interface: bool,
    /// The snapping switch, its keys and its steps.
    pub(crate) magnet: bool,
    /// The menu that turns a view.
    pub(crate) perspective: bool,
    pub(crate) layers: bool,
    pub(crate) groups: bool,
    pub(crate) handles: bool,
    pub(crate) comfort: bool,
    pub(crate) daylight: bool,
    /// The grid and the origin axes of the 3D views.
    pub(crate) grid: bool,
    /// Tracks that call methods and play sounds.
    pub(crate) calls: bool,
    /// The settings, the actions and the autoloads of the project.
    pub(crate) project: bool,
    /// Files created, moved, renamed and put in the trash.
    pub(crate) files: bool,
    /// How Godot imports a texture, a sound and a model.
    pub(crate) import: bool,
    /// The settings of the parts of a 3D model.
    pub(crate) model: bool,
    /// Breakpoints, steps and variables of a launched game.
    pub(crate) debugger: bool,
    pub(crate) export: bool,
    /// Godot's preview, then the editor, killed with unsaved work.
    pub(crate) crash: bool,
    /// Files changed by another program while they are open.
    pub(crate) external: bool,
    pub(crate) late: bool,
    /// What spans several scripts: search, tabs, completion of the scene, renames.
    pub(crate) scripts: bool,
    /// Everyday gestures: copy, paste and order nodes, save as, save all, quick opening.
    pub(crate) daily: bool,
    /// Global classes that appear, move and go.
    pub(crate) classes: bool,
    /// A project that the `start` test has just created.
    pub(crate) start: bool,
    /// Driven from outside, by `session`.
    pub(crate) session: bool,
}

impl Modes {
    /// Reads `mode:node`, the test target that `platformer.sh` passes.
    pub(crate) fn parse(value: &str) -> Option<(Self, String)> {
        let (mode, node) = value.split_once(':')?;
        if !matches!(
            mode,
            "gizmo"
                | "snap"
                | "global"
                | "planes"
                | "global-planes"
                | "selection"
                | "group"
                | "box"
                | "duplicate"
                | "rename"
                | "reparent"
                | "delete"
                | "create"
                | "optics"
                | "animation"
                | "keys"
                | "values"
                | "tracks"
                | "clips"
                | "player"
                | "bezier"
                | "curves"
                | "properties"
                | "resources"
                | "instances"
                | "inherited"
                | "tabs"
                | "level"
                | "collections"
                | "assets"
                | "editable"
                | "views"
                | "modal"
                | "modal-group"
                | "profiles"
                | "script"
                | "signals"
                | "launch"
                | "canvas"
                | "shader"
                | "audio"
                | "canvas-edit"
                | "follow"
                | "file-places"
                | "presets"
                | "docking"
                | "new-scene"
                | "placing"
                | "script-editor"
                | "shader-editor"
                | "previews"
                | "materials"
                | "new-resource"
                | "sliders"
                | "cells"
                | "tileset"
                | "tree"
                | "resize"
                | "particles"
                | "cells-edit"
                | "sprites"
                | "region"
                | "compare"
                | "batch"
                | "interface"
                | "grid"
                | "magnet"
                | "perspective"
                | "layers"
                | "groups"
                | "handles"
                | "comfort"
                | "daylight"
                | "calls"
                | "project"
                | "files"
                | "import"
                | "model"
                | "debugger"
                | "export"
                | "crash"
                | "external"
                | "late"
                | "scripts"
                | "daily"
                | "classes"
                | "start"
                | "session"
        ) {
            return None;
        }
        let mut modes = Self::default();
        modes.selection = mode == "selection";
        modes.group = mode == "group";
        modes.box_selection = mode == "box";
        modes.duplicate = mode == "duplicate";
        modes.rename = mode == "rename";
        modes.reparent = mode == "reparent";
        modes.delete = mode == "delete";
        modes.create = mode == "create";
        modes.optics = mode == "optics";
        modes.animation = mode == "animation";
        modes.keys = mode == "keys";
        modes.values = mode == "values";
        modes.tracks = mode == "tracks";
        modes.clips = mode == "clips";
        modes.player = mode == "player";
        modes.bezier = mode == "bezier";
        modes.curves = mode == "curves";
        modes.properties = matches!(mode, "properties" | "resources" | "instances" | "inherited" | "level" | "collections" | "assets" | "editable");
        modes.resources = mode == "resources";
        modes.instances = mode == "instances";
        modes.inherited = mode == "inherited";
        modes.tabs = mode == "tabs";
        modes.level = mode == "level";
        modes.collections = mode == "collections";
        modes.assets = mode == "assets";
        modes.editable = mode == "editable";
        modes.views = mode == "views";
        modes.modal = matches!(mode, "modal" | "modal-group");
        modes.modal_group = mode == "modal-group";
        modes.profiles = mode == "profiles";
        modes.script = mode == "script";
        modes.signals = mode == "signals";
        modes.launch = mode == "launch";
        modes.canvas = mode == "canvas";
        modes.shader = mode == "shader";
        modes.audio = mode == "audio";
        modes.canvas_edit = mode == "canvas-edit";
        modes.follow = mode == "follow";
        modes.file_places = mode == "file-places";
        modes.presets = mode == "presets";
        modes.docking = mode == "docking";
        modes.new_scene = mode == "new-scene";
        modes.placing = mode == "placing";
        modes.script_editor = mode == "script-editor";
        modes.shader_editor = mode == "shader-editor";
        modes.previews = mode == "previews";
        modes.materials = mode == "materials";
        modes.new_resource = mode == "new-resource";
        modes.sliders = mode == "sliders";
        modes.cells = mode == "cells";
        modes.tile_set = mode == "tileset";
        modes.tree = mode == "tree";
        modes.resize = mode == "resize";
        modes.particles = mode == "particles";
        modes.cells_edit = mode == "cells-edit";
        modes.sprites = mode == "sprites";
        modes.region = mode == "region";
        modes.compare = mode == "compare";
        modes.batch = mode == "batch";
        modes.interface = mode == "interface";
        modes.grid = mode == "grid";
        modes.magnet = mode == "magnet";
        modes.perspective = mode == "perspective";
        modes.layers = mode == "layers";
        modes.groups = mode == "groups";
        modes.handles = mode == "handles";
        modes.comfort = mode == "comfort";
        modes.daylight = mode == "daylight";
        modes.calls = mode == "calls";
        modes.project = mode == "project";
        modes.files = mode == "files";
        modes.import = mode == "import";
        modes.model = mode == "model";
        modes.debugger = mode == "debugger";
        modes.export = mode == "export";
        modes.crash = mode == "crash";
        modes.external = mode == "external";
        modes.late = mode == "late";
        modes.scripts = mode == "scripts";
        modes.daily = mode == "daily";
        modes.classes = mode == "classes";
        modes.start = mode == "start";
        modes.session = mode == "session";
        modes.gizmo = !modes.selection
            && !modes.script
            && !modes.signals
            && !modes.launch
            && !modes.canvas
            && !modes.shader
            && !modes.audio
            && !modes.canvas_edit
            && !modes.follow
            && !modes.file_places
            && !modes.presets
            && !modes.docking
            && !modes.new_scene
            && !modes.placing
            && !modes.script_editor
            && !modes.shader_editor
            && !modes.previews
            && !modes.materials
            && !modes.new_resource
            && !modes.sliders
            && !modes.cells
            && !modes.tile_set
            && !modes.tree
            && !modes.resize
            && !modes.particles
            && !modes.cells_edit
            && !modes.sprites
            && !modes.region
            && !modes.compare
            && !modes.batch
            && !modes.interface
            && !modes.grid
            && !modes.magnet
            && !modes.perspective
            && !modes.layers
            && !modes.groups
            && !modes.handles
            && !modes.comfort
            && !modes.daylight
            && !modes.calls
            && !modes.project
            && !modes.files
            && !modes.import
            && !modes.model
            && !modes.debugger
            && !modes.export
            && !modes.crash
            && !modes.external
            && !modes.late
            && !modes.scripts
            && !modes.daily
            && !modes.classes
            && !modes.start
            && !modes.session
            && !modes.modal
            && !modes.profiles
            && !modes.box_selection
            && !modes.duplicate
            && !modes.rename
            && !modes.reparent
            && !modes.delete
            && !modes.create
            && !modes.optics
            && !modes.animation
            && !modes.keys
            && !modes.values
            && !modes.tracks
            && !modes.clips
            && !modes.player
            && !modes.bezier
            && !modes.curves
            && !modes.properties
            && !modes.tabs
            && !modes.views
            && !modes.level;
        modes.planes = matches!(mode, "planes" | "global-planes");
        modes.snap = mode == "snap" || modes.planes;
        modes.global = matches!(mode, "global" | "global-planes");
        Some((modes, node.to_owned()))
    }
}

/// What the running end-to-end test remembers between its steps.
#[derive(Default)]
pub(crate) struct State {
    /// Where each named control is, and what lets it be clicked.
    pub(crate) probes: std::collections::BTreeMap<String, gpui::Hitbox>,
    pub(crate) messages: usize,
    /// The last `turn` asked, the last one answered, and the images Godot had drawn by then.
    pub(crate) turns: usize,
    pub(crate) turned: usize,
    pub(crate) images: u64,
    /// The last turn answered when the pixels of a `pixel_probe` came.
    pub(crate) pixels_after: usize,
    /// What Godot refused, until `session` reports it.
    pub(crate) errors: Vec<String>,
    /// The last edit refused, by Godot or by the editor, until `session` reports it.
    pub(crate) refused: Option<String>,
    /// Godot acknowledged the test node's selection in this message.
    pub(crate) selection_ack: bool,
    pub(crate) scene_row: Option<Point<Pixels>>,
    pub(crate) drop_row: Option<Point<Pixels>>,
    pub(crate) visibility_button: Option<Point<Pixels>>,
    pub(crate) camera_view_button: Option<Point<Pixels>>,
    pub(crate) optic_buttons: std::collections::HashMap<Property, Point<Pixels>>,
    pub(crate) points: std::collections::HashMap<String, Point<Pixels>>,
    /// The check to run when Godot next lists the selected node's properties.
    pub(crate) props_next: Option<u8>,
    pub(crate) animation_probes: usize,
    /// How many sounds the animation preview started.
    pub(crate) heard: usize,
    /// The curve key the curves test expects Godot to describe next.
    pub(crate) curve: Option<animation::curves::BezierKey>,
    pub(crate) key_times: Vec<f64>,
    pub(crate) values_key: Option<(usize, Vec<f64>)>,
    pub(crate) track_paths: Vec<String>,
    pub(crate) multi: Option<(f64, f64, usize, usize)>,
    pub(crate) step: usize,
    /// In place of the detail of every panel's header.
    pub(crate) detail: Option<gpui::SharedString>,
    /// Where the synthetic pointer waits for a tooltip, and since when.
    pub(crate) hovering: Option<(Point<Pixels>, std::time::Instant)>,
    pub(crate) start: Option<Pose>,
    pub(crate) poses: Vec<Pose>,
    pub(crate) group_poses: Vec<Vec<NodePose>>,
    pub(crate) preview: bool,
    pub(crate) button: Option<(Component, Point<Pixels>)>,
    pub(crate) axes_button: Option<Point<Pixels>>,
    pub(crate) box_end: Option<Point<Pixels>>,
    /// A handle of the gizmo, and a point further along its axis.
    pub(crate) handle: Option<(Point<Pixels>, Point<Pixels>)>,
    pub(crate) places: Option<placing::Places>,
    pub(crate) places_asked: bool,
    pub(crate) create_button: Option<Point<Pixels>>,
    pub(crate) create_position: Option<Axes>,
}

impl State {
    /// Whether Godot answered the last turn.
    pub(crate) fn turn_answered(&self) -> bool {
        self.turned == self.turns
    }

    /// Keeps where a named control is, so that `session` can click it. Its middle.
    pub(crate) fn mark(&mut self, name: String, hitbox: gpui::Hitbox) -> Point<Pixels> {
        let point = hitbox.bounds.center();
        self.probes.insert(name, hitbox);
        point
    }

    /// The next frame says again where each control is.
    pub(crate) fn forget(&mut self) {
        self.points.clear();
        self.probes.clear();
    }

    /// The arrow to click when a row of tabs or menus hides this control.
    pub(crate) fn arrow_to(&self, name: &str) -> Option<String> {
        let control = self.probes.get(name)?;
        let (place, row) = (control.bounds, control.content_mask.bounds);
        if row.contains(&place.center()) {
            return None;
        }
        let side = if place.center().x < row.left() { ":left" } else { ":right" };
        // Both arrows are after the row.
        let beside = |arrow: &gpui::Hitbox| arrow.bounds.top() < place.bottom() && arrow.bounds.bottom() > place.top() && arrow.bounds.left() >= row.right() - px(1.);
        let arrows = self.probes.iter().filter(|(name, arrow)| name.starts_with("strip:") && name.ends_with(side) && beside(arrow));
        arrows.min_by(|(_, a), (_, b)| f32::from(a.bounds.left()).total_cmp(&f32::from(b.bounds.left()))).map(|(name, _)| name.clone())
    }
}

impl Workbench {
    /// Says why an edit was not done.
    pub(crate) fn refuse(&mut self, error: String) {
        if self.modes.session {
            self.test.refused = Some(error.clone());
        }
        self.status = error;
    }

    /// The same for an edit that no end-to-end test expects to be refused: it fails there.
    /// A session goes on, as the editor does.
    pub(crate) fn refuse_edit(&mut self, what: &str, error: String) {
        assert!(self.verify.is_none() || self.modes.session, "{what}: {error}");
        self.refuse(error);
    }

    /// Asks Godot to say when it is done with all that was asked before, and with what that
    /// left for the end of its frame, as an image to draw. Gives the number that
    /// `test.turned` then reaches.
    pub(crate) fn ask_turn(&mut self) -> Option<usize> {
        self.test.turns += 1;
        let turn = self.test.turns;
        self.engine.send(&format!("turn {turn}")).is_ok().then_some(turn)
    }
}

/// One wait for Godot. A Godot that stopped lost what it was asked, so it is asked a turn
/// again now and then. The first answer ends the wait: a Godot that takes longer than that
/// for an image would always be late on the last one asked.
#[cfg(any(test, feature = "testing"))]
#[derive(Default)]
pub(crate) struct Round {
    /// The first turn asked.
    pub(crate) turn: Option<usize>,
    asked: Option<std::time::Instant>,
}

#[cfg(any(test, feature = "testing"))]
impl Round {
    /// Whether to ask a turn now.
    pub(crate) fn asks(&mut self, now: std::time::Instant) -> bool {
        let asks = self.asked.is_none_or(|at| now.duration_since(at) > std::time::Duration::from_secs(1));
        if asks {
            self.asked = Some(now);
        }
        asks
    }

    pub(crate) fn ends(&self, turned: usize) -> bool {
        self.turn.is_some_and(|turn| turned >= turn)
    }
}

/// How long a test may take. `WORKBENCH_PATIENCE` multiplies it, where no graphics card
/// draws: these limits stop a test that hangs, they do not measure the editor.
pub(crate) fn patience(seconds: u64) -> std::time::Duration {
    let times = std::env::var("WORKBENCH_PATIENCE").ok().and_then(|times| times.parse().ok()).unwrap_or(1);
    std::time::Duration::from_secs(seconds * times)
}

/// Until Godot is done with all that the test asked before: see `ask_turn`. The conditions
/// of the test then see what its last step did, however slow the computer. Without a
/// preview to ask, for a demo, or with `check.sh e2e --isolated`, `rest` milliseconds.
pub(crate) async fn turn(entity: &gpui::WeakEntity<Workbench>, cx: &mut gpui::AsyncWindowContext, rest: u64) {
    use std::time::{Duration, Instant};
    let runs = |this: &Workbench| matches!(this.revival.state, revival::State::Running | revival::State::Loading) && !this.revival.silent;
    let asked = entity.update(cx, |this, _| {
        if demo::enabled() || std::env::var_os("WORKBENCH_ISOLATED").is_some() || !runs(this) { None } else { this.ask_turn() }
    });
    let start = Instant::now();
    loop {
        // One look of the windowless editor at what came: see `headless::PAUSE`.
        cx.background_executor().timer(Duration::from_millis(4)).await;
        let answered = match asked {
            Ok(Some(turn)) => entity.update(cx, |this, _| this.test.turned >= turn || !runs(this)).unwrap_or(true) || start.elapsed() > patience(2),
            _ => start.elapsed() >= Duration::from_millis(rest),
        };
        if answered {
            return;
        }
    }
}

/// The end of a part of the test, for the times that `check.sh` reports.
pub(crate) fn mark(name: &str) {
    if let Some(folder) = std::env::var_os("WORKBENCH_TIMES") {
        let _ = std::fs::write(Path::new(&folder).join(name), "");
    }
}

/// The placeholder macOS text backend reports layout metrics but no pixels.
pub(crate) fn verify_text_pixels(platform: &dyn gpui::Platform) {
    let text = platform.text_system();
    for (label, semibold) in [
        ("Arbre de scène", true),
        ("Vue 3D", true),
        ("Inspecteur", true),
        ("Enregistrer", false),
    ] {
        let mut font = gpui::Font::default();
        if semibold {
            font.weight = gpui::FontWeight::SEMIBOLD;
        }
        let font_id = text.font_id(&font).expect("system UI font unavailable");
        for ch in label.chars().filter(|ch| !ch.is_whitespace()) {
            let glyph_id = text.glyph_for_char(font_id, ch).expect("missing UI glyph");
            let params = gpui::RenderGlyphParams {
                font_id,
                glyph_id,
                font_size: px(14.),
                subpixel_variant: gpui::point(0, 0),
                scale_factor: 2.,
                is_emoji: false,
                subpixel_rendering: false,
                dilation: 0,
            };
            let bounds = text
                .glyph_raster_bounds(&params)
                .expect("glyph bounds unavailable");
            let (_, pixels) = text
                .rasterize_glyph(&params, bounds)
                .expect("glyph rasterization failed");
            assert!(
                pixels.iter().any(|pixel| *pixel > 0),
                "blank glyph {ch:?} in {label}"
            );
        }
        println!("FONT PIXELS PASS {label}");
    }
}

/// macOS stops the frames of a window that something covers. Tests run behind
/// other windows, several at once, so they draw for themselves meanwhile.
pub(crate) fn keep_drawing_when_hidden(window: &mut Window, cx: &mut Context<Workbench>) {
    cx.spawn_in(window, async move |_, cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            let drawn = cx.update(|window, cx| {
                if window.visibility() == gpui::WindowVisibility::Hidden {
                    window.draw(cx).clear(cx);
                }
            });
            if drawn.is_err() {
                break;
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::Round;
    use std::time::{Duration, Instant};

    #[test]
    fn a_godot_slower_than_the_questions_still_ends_a_round() {
        let (start, mut round, mut turns) = (Instant::now(), Round::default(), 0);
        let ended = (0..200).map(|tick| tick * 100).find(|at| {
            if round.asks(start + Duration::from_millis(*at)) {
                turns += 1;
                round.turn = round.turn.or(Some(turns));
            }
            // An image takes 1.1 s, and answers what was asked before it.
            round.ends((*at as usize / 1100).min(turns.saturating_sub(1)))
        });
        assert_eq!(ended, Some(1100));
    }
}
