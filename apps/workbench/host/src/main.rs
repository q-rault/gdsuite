//! GDSuite Workbench's editor: the window, the open scene and its edits. Godot
//! draws the 3D and 2D view in a separate preview process (`preview/engine.gd`)
//! and answers the editor's commands over a socket.
//!
//! - `start` is the window that lists, opens and creates projects.
//! - `startup` opens a scene and starts the preview.
//! - `messages` handles what the preview sends back, by domain.
//! - `editing` changes the scene: gestures, structure, history and saving.
//! - `panels` lays out the window and draws its main panels.
//! - `verify` holds the end-to-end tests that `tests/platformer.sh` runs.

// The editor.
mod editing;
mod messages;
mod panels;
mod particles;
mod startup;
mod verify;

// The scene and its files.
mod assets;
mod collections;
mod colors;
mod design;
mod fit;
mod document;
mod file_actions;
mod files;
mod find_files;
mod godot;
mod icons;
mod import;
mod layers;
mod level;
mod previews;
mod relocate;
mod tabs;
mod transform;

// Panels and tools.
mod animation;
mod canvas_layout;
mod canvas_snapping;
mod audio;
mod batch;
mod cells;
mod compare;
mod sprites;
mod tile_set;
mod tree_tools;
mod inspector;
mod keys;
mod groups;
mod handles;
#[cfg(feature = "testing")]
mod headless;
mod steps;
mod launch;
#[cfg(feature = "testing")]
mod layout_check;
mod modal;
mod numbers;
mod optics;
mod output;
mod own_colors;
mod project;
mod projects;
mod properties;
mod ramps;
mod value_drag;
mod script;
mod mutants;
#[cfg(feature = "testing")]
mod actions;
#[cfg(feature = "testing")]
mod live;
#[cfg(feature = "testing")]
mod session;
mod signals;
mod sketch;
mod snapping;
mod views;

// What differs from one system to another.
mod system;

// After a crash.
mod classes;
mod dimmed;
mod external;
mod process_import;
mod recovery;
mod revival;

// Window, layout and commands.
mod commands;
mod context_menu;
mod create_dialog;
mod daylight;
mod debugger;
mod export;
mod demo;
mod layout;
mod panel_menus;
mod popup;
mod search;
mod start;
mod strip;
mod theme;
mod vertex_snap;
mod workspaces;

use verify::{
    TestInput, keep_drawing_when_hidden, run_test_input, test_key, test_text,
    verify_panel_editing, verify_text_pixels,
};
use messages::Update;
use layout::Panel;
use document::{
    Document, EditKind, FileText, InstancePlacement, Instanced, NodeKind, SceneChange, SceneOperation, TransformChange, duplication_roots,
};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    App, Bounds, Context, FocusHandle, MouseButton, Pixels, Point, Window,
    WindowBounds, WindowOptions, canvas, div, prelude::*, px, rgb, size, uniform_list,
};
use optics::{Property, PropertyValue};
use serde::Deserialize;
use shared::{Engine, Event};
use system::Layer;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use theme::control as button;
use transform::{Axes, Component, Pose};

struct Images {
    generation: u64,
    surfaces: Vec<shared::SharedImage>,
}
unsafe impl Send for Images {}

#[derive(Clone, Deserialize)]
pub(crate) struct SceneNode {
    path: String,
    name: String,
    class: String,
    depth: usize,
    spatial: bool,
    #[serde(default)]
    canvas: bool,
    #[serde(default)]
    control: bool,
    #[serde(default)]
    container: bool,
    #[serde(default)]
    managed: bool,
    local: bool,
    /// A child of an instance whose children the scene makes editable.
    #[serde(default)]
    editable: bool,
    inherited: bool,
    base_id: i64,
    child_count: usize,
    visible: Option<bool>,
    optics: Option<optics::Optics>,
    #[serde(default)]
    signals: Vec<signals::Signal>,
    #[serde(default)]
    script_methods: Vec<String>,
    #[serde(default)]
    script_path: String,
    #[serde(default)]
    unique: bool,
    /// The scene it is an instance of.
    #[serde(default)]
    instance: String,
    /// Whether it is shown, for the nodes that can be hidden.
    #[serde(default)]
    seen: Option<bool>,
    #[serde(default)]
    groups: Vec<groups::NodeGroup>,
    /// A click in the view leaves it alone.
    #[serde(default)]
    locked: bool,
    /// A click on a child takes it instead.
    #[serde(default)]
    grouped: bool,
}

impl SceneNode {
    /// What the completion of scripts needs of it.
    fn for_completion(&self) -> script::scene_names::SceneNode {
        script::scene_names::SceneNode {
            path: self.path.clone(),
            class: self.class.clone(),
            unique: self.unique,
            script: (!self.script_path.is_empty()).then(|| self.script_path.clone()),
        }
    }
}

#[derive(Deserialize)]
struct OverrideDelta {
    before: Option<String>,
    after: Option<String>,
    order: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct NodePose {
    path: String,
    pose: Pose,
}

struct SceneRowDrag(String);

/// Tests get no Dock icon, and stay behind the application the user is typing in.
fn platform(verify: bool) -> std::rc::Rc<dyn gpui::Platform> {
    let platform = gpui_platform::current_platform(false);
    if verify {
        platform.set_activation_policy(gpui::ActivationPolicy::Accessory);
    }
    platform
}

struct Options {
    godot: PathBuf,
    preview: PathBuf,
    scene: String,
    document: PathBuf,
    verify: Option<String>,
    modes: verify::Modes,
}

struct PendingEdit {
    path: String,
    component: Component,
    before: Pose,
}

enum DragEdit {
    Single(PendingEdit),
    Group {
        before: Vec<NodePose>,
        allowed: bool,
    },
}

struct ViewportDrag {
    id: u64,
    component: Component,
    started: Option<DragEdit>,
    ending: bool,
    /// Set for Blender's G, R and S, which start without a click.
    modal: Option<modal::Modal>,
}

/// The material file of the coin, which the tabs test changes in the coin tab.
const COIN_MATERIAL: &str = "res://coin/coin_material.tres";

enum ReloadAction {
    Edit(SceneChange),
    History { redo: bool, operation: SceneOperation },
    /// Another tab is shown; `back` is the tab to return to if Godot cannot open it.
    Switch { back: usize },
    /// A closed tab's unsaved resource files go back to their saved version.
    Refresh,
    /// A file of the project changed place, and the scene names it.
    Files { status: String },
    /// A new Godot process takes the scene back.
    Restore,
    /// Unsaved work found at launch comes back, as this many edits.
    Recover { edits: usize },
    /// Files changed outside Workbench; `back` is the scene as it was before it was read again.
    External { status: String, back: Option<Box<Document>> },
}

struct RenameInput {
    path: String,
    text: String,
    select_all: bool,
}

impl RenameInput {
    fn insert(&mut self, text: &str) {
        if text.is_empty() || text.chars().any(char::is_control) {
            return;
        }
        if std::mem::take(&mut self.select_all) {
            self.text.clear();
        }
        self.text.push_str(text);
    }
}

struct PendingReload {
    action: ReloadAction,
    _snapshot: tempfile::NamedTempFile,
}

struct Workbench {
    engine: Engine,
    /// Where the preview's process sends its updates, and shows its frames.
    events: mpsc::UnboundedSender<Update>,
    layer: Layer,
    /// Something floats over the 3D view, which has a hole.
    covered: Option<(Bounds<Pixels>, dimmed::Cover)>,
    revival: revival::Revival,
    classes: classes::Classes,
    node_classes: create_dialog::NodeClasses,
    /// The new scene shown needs a name to be saved.
    naming_scene: bool,
    recovery: recovery::Recovery,
    external: external::External,
    /// What the menu bar shows, to set it again only when it changes.
    menu_state: Option<commands::MenuState>,
    /// The keys of the keyboard layout that type the characters of the shortcuts.
    key_equivalents: commands::KeyEquivalents,
    camera_view: Option<String>,
    document: Document,
    native: system::View,
    layout: layout::Layout,
    workspace_controls: workspaces::WorkspaceControls,
    view: Bounds<Pixels>,
    scene_pane: Bounds<Pixels>,
    tree_scroll: gpui::UniformListScrollHandle,
    godot: godot::GodotInterface,
    files: files::Files,
    output: output::Output,
    animation: animation::Animation,
    properties: properties::Properties,
    /// The other open scenes.
    tabs: tabs::Tabs,
    /// The views of the 3D view, as Godot placed them in the image, and the active one.
    views: Vec<views::ViewRow>,
    active_view: usize,
    inspector_pane: Bounds<Pixels>,
    last_pointer: Option<Point<Pixels>>,
    pending_pose: bool,
    pending_edit: Option<PendingEdit>,
    pending_group_history: Option<bool>,
    pending_reload: Option<PendingReload>,
    add_palette: bool,
    command_search: Option<search::CommandSearch>,
    /// The nodes to paste, kept from one scene to the other.
    clipboard: Option<document::Clip>,
    /// The paths that cut nodes take with the paste under way, and the scene before the cut.
    pasting: Option<(String, Vec<(String, String)>)>,
    context_menu: Option<context_menu::ContextMenu>,
    script: script::ScriptEditor,
    launcher: launch::Launcher,
    debugger: debugger::Debugger,
    signal_picker: Option<signals::Picker>,
    /// The open menu of a panel header, and its index in that panel.
    header_menu: Option<(Panel, usize)>,
    placing: Option<NodeKind>,
    pending_placement: Option<(u64, NodeKind, String)>,
    /// A scene dropped in the 3D view: its path from the project root and its text.
    pending_instance: Option<(u64, PathBuf, String)>,
    pending_tree_instance: Option<(u64, PathBuf, String, String)>,
    pending_reparent: Option<(u64, String, String)>,
    tree_dragging: bool,
    group_editable: bool,
    structural_editable: bool,
    canvas_anchors: bool,
    canvas_presets: bool,
    /// The handles around a sprite change its region.
    resizes_region: bool,
    /// What to say once the tree changed.
    tree_message: String,
    tree_tools: tree_tools::TreeTools,
    /// The steps of the snapping show under the header of the 3D view.
    snapping_shown: bool,
    daylight_shown: bool,
    own: own_colors::OwnPicker,
    /// Set while B is held over the 3D view.
    vertex_snap: Option<vertex_snap::VertexSnap>,
    canvas_pixels_verified: bool,
    /// The color at the center of the preview, when a test asked for it.
    pixels: Option<[f32; 3]>,
    /// What changed in each view, when the test of the grid asked for it.
    guides_seen: Option<Vec<messages::GuidesRow>>,
    /// Godot's pictures of the resources shown.
    previews: previews::Previews,
    ramps: ramps::Ramps,
    values: value_drag::Values,
    layers: layers::Layers,
    groups: groups::Groups,
    /// The line of the history on the way to it.
    goal: Option<steps::Goal>,
    cells: cells::Cells,
    tile_sets: tile_set::TileSets,
    sprites: sprites::Sprites,
    particles: particles::Particles,
    project: project::Project,
    imports: import::Imports,
    exports: export::Exports,
    audio: audio::Audio,
    find_files: find_files::FindFiles,
    compare: compare::Comparison,
    batch: batch::Batch,
    viewport_drag: Option<ViewportDrag>,
    point_mode: handles::PointMode,
    gesture_id: u64,
    nodes: Arc<Vec<SceneNode>>,
    selecting: editing::selection::Selecting,
    waiting: editing::waiting::Waiting,
    /// The 3D or 2D view, as it was last drawn.
    view_box: Option<gpui::Hitbox>,
    selection: String,
    selected_paths: Arc<Vec<String>>,
    pose: Option<Pose>,
    component: Component,
    global_axes: bool,
    status: String,
    scene: String,
    preview: PathBuf,
    step_indices: [usize; 3],
    number_input: Option<inspector::NumberInput>,
    rename_input: Option<RenameInput>,
    focus: FocusHandle,
    frames: bool,
    verify: Option<String>,
    /// Which end-to-end test runs, if any.
    modes: verify::Modes,
    /// What the running end-to-end test remembers between its steps.
    test: verify::State,
    close_prompt: bool,
    /// Closing was asked while the scene was loading: it happens right after.
    close_waits: bool,
}

impl Workbench {

    /// Godot ends an animation preview before commands that change or read the real pose.
    fn send_command(&mut self, command: &str) -> std::io::Result<()> {
        let kind = command.split(' ').next().unwrap_or_default();
        if self.animation.previewing
            && matches!(
                kind,
                "select" | "edit" | "restore" | "restore_group" | "reload_scene" | "place_node" | "pointer_down"
            )
        {
            self.animation.halt();
        }
        if self.revival.state == revival::State::Starting || self.revival.state == revival::State::Stopped {
            return Err(std::io::Error::other("L’aperçu est arrêté."));
        }
        // A gesture on a view that no longer moves would only fill the socket.
        if self.revival.silent && matches!(kind, "orbit" | "zoom") {
            return Ok(());
        }
        self.engine.send(command)
    }

    fn send(&mut self, command: &str) {
        if let Err(error) = self.send_command(command)
            && !self.revival.active()
        {
            self.status = format!("Le viewport Godot est indisponible. {error}");
        }
    }

    fn busy(&self) -> bool {
        matches!(self.revival.state, revival::State::Starting | revival::State::Loading)
            || self.revival.stopping()
            || self.waiting.behind()
            || self.busy_with_godot()
    }

    /// Whether an answer of Godot will change the scene or the selection.
    fn busy_with_godot(&self) -> bool {
        self.pending_pose
            || self.pending_reload.is_some()
            || self.pending_placement.is_some()
            || self.pending_instance.is_some()
            || self.pending_tree_instance.is_some()
            || self.pending_reparent.is_some()
            || self.viewport_drag.is_some()
            || self.animation.pending_keys.is_some()
    }

    fn set_selection(&mut self, paths: Vec<String>, pose: Option<Pose>) {
        if *self.selected_paths != paths {
            self.canvas_presets = false;
            self.set_point_mode(handles::PointMode::Edit);
            self.signal_picker = None;
            self.number_input = None;
            if self.rename_input.take().is_some() {
                self.status.clear();
            }
        }
        if self.camera_view.as_ref().is_some_and(|path| paths.as_slice() != [path.as_str()]) {
            self.leave_camera_view();
        }
        self.selection = paths.last().cloned().unwrap_or_default();
        self.group_editable = paths.len() > 1
            && !self.nodes.iter().any(|row| row.inherited && paths.contains(&row.path))
            && self.document.editable_group(&paths);
        let canvas = self.canvas_scene();
        let roots = duplication_roots(&paths)
            .into_iter()
            .collect::<HashSet<_>>();
        self.structural_editable = !roots.is_empty()
            && !roots.contains(".")
            && self
                .nodes
                .iter()
                .filter(|row| row.local && (if canvas { row.canvas } else { row.spatial }) && roots.contains(row.path.as_str()))
                .count()
                == roots.len();
        if let [path] = paths.as_slice() {
            self.follow_animation_player(path);
        }
        self.selected_paths = Arc::new(paths);
        self.pose = pose.filter(|_| self.selected_paths.len() == 1);
        self.update_gizmo();
        self.follow_cells();
        self.tile_sets.stale = true;
        self.sprites.stale = true;
        // A reload stops what Godot was looking at.
        self.drop_particle_requests();
        self.refresh_cutter();
        self.request_properties();
    }

    fn animation_tracks_of(&self, clip: &str) -> Vec<String> {
        let player = self.animation.players.iter().find(|player| Some(&player.path) == self.verify.as_ref());
        let clip = player.and_then(|player| player.animations.iter().find(|candidate| candidate.name == clip));
        clip.map(|clip| clip.tracks.iter().map(|track| track.path.clone()).collect()).unwrap_or_default()
    }

}

const PANE_HEADER: f32 = 44.;
const ROW_HEIGHT: f32 = 28.;
const TOOLBAR: f32 = 53.;
const STATUS_BAR: f32 = 30.;
/// The smallest window.
pub(crate) const SMALLEST: (f32, f32) = (820., 480.);

static TESTING: AtomicBool = AtomicBool::new(false);

/// Whether a test or a session runs: Godot then makes no sound.
pub(crate) fn testing() -> bool {
    TESTING.load(Ordering::Relaxed)
}

/// Whether the editor runs without a window: only the test build can.
/// GPUI then leaves a few of macOS's services out, and stops if they are called.
pub(crate) fn windowless() -> bool {
    cfg!(feature = "testing") && std::env::var_os("WORKBENCH_HEADLESS").is_some_and(|value| !value.is_empty())
}

pub(crate) fn move_window(window: &Window) {
    if !windowless() {
        window.start_window_move();
    }
}

fn prepare(cx: &mut App) {
    script::component::init(cx);
    godot::load_font(cx);
    let equivalents = commands::KeyEquivalents::current(cx);
    let bindings = commands::bindings(commands::KeymapId::default(), &equivalents, cx);
    cx.bind_keys(bindings);
}

#[cfg(feature = "testing")]
fn run_windowless(options: Options) {
    let Some(node) = options.verify.clone() else {
        // Such as another project opened from a session: nobody could close it.
        eprintln!("Error: without a window, only a test or a session can run.");
        std::process::exit(1);
    };
    let session = options.modes.session;
    let host = headless::Host::new(window_size(&options), session.then(layout_check::Ink::default), prepare, |window, cx| {
        Workbench::open(options, window, cx).unwrap_or_else(|error| panic!("{error}"))
    });
    if session { session::run(host, &node) } else { host.run("QUIT PASS last window closed") }
}

/// Demonstrations use the default window size, so they look like a real session.
/// Animation tests need the panel's default height for its rows and tracks.
fn window_size(options: &Options) -> gpui::Size<Pixels> {
    let animation_test = options.modes.animation
        || options.modes.keys
        || options.modes.values
        || options.modes.tracks
        || options.modes.clips
        || options.modes.player
        || options.modes.bezier
        || options.modes.curves
        || options.modes.properties
        || options.modes.project
        || options.modes.files
        || options.modes.import
        || options.modes.model
        || options.modes.debugger
        || options.modes.export
        || options.modes.interface
        || options.modes.presets
        || options.modes.comfort
        || options.modes.sprites
        || options.modes.tree
        || options.modes.particles
        || options.modes.cells_edit
        || options.modes.region
        || options.modes.grid
        || options.modes.tabs
        || options.modes.level
        || options.modes.session;
    if options.modes.profiles {
        // The size of the picture of Godot's own editor in docs/demos.
        size(px(1440.), px(870.))
    } else if options.verify.is_some() && !demo::enabled() && !animation_test {
        size(px(820.), px(580.))
    } else {
        size(px(1240.), px(760.))
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    // Without a scene, `open.sh` asks for one of these.
    match std::env::args().nth(1).as_deref() {
        Some("--start") => return start::run(args.nth(1)),
        Some("--scene") => return start::print_scene(args.nth(1)),
        #[cfg(feature = "testing")]
        Some("--do") => return session::ask(std::env::args().skip(2)),
        #[cfg(feature = "testing")]
        Some("--planted") => {
            shared::without_dock_icon();
            return layout_check::planted::run();
        }
        _ => {}
    }
    let mut next = || args.next().expect("launch with open.sh");
    let mut options = Options {
        godot: next().into(),
        preview: next().into(),
        scene: next().into_string().expect("UTF-8 scene name"),
        document: next().into(),
        verify: args
            .next()
            .map(|value| value.into_string().expect("UTF-8 verification path")),
        modes: verify::Modes::default(),
    };
    if let Some((modes, node)) = options.verify.as_deref().and_then(verify::Modes::parse) {
        options.modes = modes;
        options.verify = Some(node);
    }
    // The `start` test records the window that opened this one.
    if let Some(name) = std::env::args().nth(5).filter(|_| !options.modes.start) {
        demo::start(name.split(':').next().filter(|_| name.contains(':')).unwrap_or("inspector"));
    }
    let verify = options.verify.is_some();
    TESTING.store(verify, Ordering::Relaxed);
    if verify {
        shared::without_dock_icon();
    }
    #[cfg(feature = "testing")]
    if windowless() {
        return run_windowless(options);
    }
    assert!(!options.modes.session, "a session runs without a window, in the test build");
    let platform = platform(verify);
    if verify {
        verify_text_pixels(platform.as_ref());
    }
    gpui::Application::with_platform(platform).with_assets(icons::Assets).run(move |cx: &mut App| {
        prepare(cx);
        cx.set_menus(commands::menus(theme::godot(), |_| false));
        let viewport = window_size(&options);
        let bounds = Bounds::centered(None, viewport, cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(SMALLEST.0), px(SMALLEST.1))),
                // Tests open behind the active app, so the user keeps their keyboard.
                focus: !verify,
                // Both interfaces draw their own title bar, as Godot does on macOS.
                titlebar: Some(gpui::TitlebarOptions {
                    title: None,
                    appears_transparent: true,
                    traffic_light_position: Some(gpui::point(px(13.), px(14.))),
                }),
                app_owns_titlebar_drag: true,
                ..Default::default()
            },
            move |window, cx| {
                let root = cx.new(|cx| {
                    Workbench::open(options, window, cx).unwrap_or_else(|error| panic!("{error}"))
                });
                #[cfg(feature = "testing")]
                if let Ok(path) = std::env::var("WORKBENCH_SOCKET") {
                    live::serve(&path, &root, window, cx);
                }
                root
            },
        )
        .detach();
        cx.on_window_closed(move |cx, _| {
            if cx.windows().is_empty() {
                demo::finish();
                if verify {
                    println!("QUIT PASS last window closed");
                }
                cx.quit();
            }
        })
        .detach();
        if !verify {
            cx.activate(true);
        }
    });
}
