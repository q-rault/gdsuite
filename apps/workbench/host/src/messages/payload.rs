//! The fields of the larger messages, one struct per message.

use crate::*;

#[derive(Deserialize)]
pub(crate) struct Ready {
    pub(crate) nodes: Vec<SceneNode>,
    #[serde(default)]
    pub(crate) animations: Vec<animation::Player>,
}

#[derive(Deserialize)]
pub(crate) struct Placement {
    pub(crate) id: u64,
    pub(crate) position: Option<Axes>,
}

#[derive(Deserialize)]
pub(crate) struct InstanceTarget {
    pub(crate) request: u64,
    pub(crate) error: Option<String>,
    pub(crate) name: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Reparent {
    pub(crate) request: u64,
    pub(crate) error: Option<String>,
    pub(crate) before: Option<transform::Pose>,
    pub(crate) after: Option<transform::Pose>,
    pub(crate) world_pose: Option<transform::Pose>,
    #[serde(default)]
    pub(crate) tracks: Vec<document::TrackUse>,
}

#[derive(Deserialize)]
pub(crate) struct Reloaded {
    pub(crate) nodes: Vec<SceneNode>,
    pub(crate) paths: Vec<String>,
    pub(crate) pose: Option<transform::Pose>,
    pub(crate) world_pose: Option<transform::Pose>,
    pub(crate) camera_view: Option<String>,
    #[serde(default)]
    pub(crate) animations: Vec<animation::Player>,
}

#[derive(Deserialize)]
pub(crate) struct AnimationReset {
    pub(crate) restored: usize,
    pub(crate) mismatched: usize,
}

#[derive(Deserialize)]
pub(crate) struct AnimationKeys {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) resource: Option<String>,
    /// The keys of each edited track, before and after.
    #[serde(default)]
    pub(crate) edits: Vec<animation::KeyEdit>,
    #[serde(default)]
    pub(crate) times: Vec<f64>,
    /// The track and time of each key to select again.
    #[serde(default)]
    pub(crate) select: Vec<(usize, f64)>,
    #[serde(default)]
    pub(crate) files: Vec<UsedFile>,
}

/// A file named by the text of an animation.
#[derive(Deserialize)]
pub(crate) struct UsedFile {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    uid: String,
}

impl UsedFile {
    pub(crate) fn external(&self) -> crate::document::ExternalFile<'_> {
        crate::document::ExternalFile { kind: &self.kind, uid: &self.uid, path: &self.path }
    }
}

/// The methods a key of a track can call.
#[derive(Deserialize)]
pub(crate) struct AnimationMethods {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) methods: Vec<animation::MethodChoice>,
}

#[derive(Deserialize)]
pub(crate) struct AnimationTracks {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) resource: Option<String>,
    #[serde(default)]
    pub(crate) before: String,
    #[serde(default)]
    pub(crate) after: String,
    #[serde(default)]
    pub(crate) track: i64,
    #[serde(default)]
    pub(crate) files: Vec<UsedFile>,
}

#[derive(Deserialize)]
pub(crate) struct AnimationClip {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    /// The animation also creates the player's default library.
    #[serde(default)]
    pub(crate) first: bool,
    #[serde(default)]
    pub(crate) op: String,
    #[serde(default)]
    pub(crate) resource: Option<String>,
    #[serde(default)]
    pub(crate) library_resource: Option<String>,
    #[serde(default)]
    pub(crate) library: String,
    #[serde(default)]
    pub(crate) key: String,
    #[serde(default)]
    pub(crate) new_key: String,
    #[serde(default)]
    pub(crate) files: Vec<UsedFile>,
    #[serde(default)]
    pub(crate) before: String,
    #[serde(default)]
    pub(crate) after: String,
}

#[derive(Deserialize)]
pub(crate) struct NodeProperties {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) groups: Vec<properties::PropertyGroup>,
}

#[derive(Deserialize)]
pub(crate) struct CellsPalette {
    pub(crate) path: String,
    /// The TileSet or the MeshLibrary.
    pub(crate) library: String,
    /// Changes with anything the palette shows.
    pub(crate) signature: String,
    /// The terrains of each terrain set.
    pub(crate) terrains: Vec<Vec<cells::Terrain>>,
    pub(crate) sources: Vec<cells::Source>,
    pub(crate) items: Vec<cells::Named>,
}

/// A change of a TileSet, as the lines to write.
#[derive(Deserialize)]
pub(crate) struct TileSetEdit {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    /// The file that holds the TileSet, or empty for the scene.
    #[serde(default)]
    pub(crate) file: String,
    #[serde(default)]
    pub(crate) set: String,
    #[serde(default)]
    pub(crate) steps: Vec<document::Step>,
}

/// What the picker or a selection found: cells, each with its source, its place
/// in the atlas, its alternative and its place in the pattern, or a mesh.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Picked {
    Tiles(Vec<[i64; 6]>),
    Item(i64),
}

/// A stroke on the cells of a node, with its line before and after.
#[derive(Deserialize)]
pub(crate) struct CellsEnd {
    pub(crate) id: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) property: String,
    #[serde(default)]
    pub(crate) before: Option<document::CellsText>,
    #[serde(default)]
    pub(crate) after: Option<document::CellsText>,
    #[serde(default)]
    pub(crate) order: Vec<String>,
    #[serde(default)]
    pub(crate) picked: Option<Picked>,
    /// How many cells are selected.
    #[serde(default)]
    pub(crate) chosen: usize,
    /// Whether the next click puts the copied cells.
    #[serde(default)]
    pub(crate) pasting: bool,
}

#[derive(Deserialize)]
pub(crate) struct CellsChosen {
    pub(crate) path: String,
    pub(crate) count: usize,
}

#[derive(Deserialize)]
pub(crate) struct CanvasEnd {
    pub(crate) id: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    pub(crate) nodes: Vec<document::CanvasNode>,
}

#[derive(Deserialize)]
pub(crate) struct NodeProperty {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) property: String,
    #[serde(default)]
    pub(crate) before: Option<String>,
    #[serde(default)]
    pub(crate) after: Option<String>,
    #[serde(default)]
    pub(crate) order: Vec<String>,
    /// The script variables holding nodes, for the node's header, when the node has a script.
    #[serde(default)]
    pub(crate) node_paths: Option<Vec<String>>,
    /// The embedded resource that holds the property, or empty for the node itself.
    #[serde(default)]
    pub(crate) resource: String,
    /// The lines to write instead of `property`, when an edit changes several
    /// lines of a resource, or one the file may leave out.
    #[serde(default)]
    pub(crate) changes: Vec<document::CanvasProperty>,
    /// The resource file of the project that holds the property, res://….tres,
    /// with `resource` naming one of its sub-resources, or empty for its [resource].
    #[serde(default)]
    pub(crate) file: String,
}

#[derive(Deserialize)]
pub(crate) struct NodeResourceNew {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) resource: String,
    #[serde(default)]
    pub(crate) property: String,
    #[serde(default)]
    pub(crate) class: String,
    #[serde(default)]
    pub(crate) order: Vec<String>,
    /// The resource file of the project that holds the slot, or empty for the scene.
    #[serde(default)]
    pub(crate) holder: String,
}

#[derive(Deserialize)]
pub(crate) struct NodeResourceSave {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) path: String,
    /// The scene id of the embedded resource now in the file.
    #[serde(default)]
    pub(crate) embedded: String,
    #[serde(default)]
    pub(crate) file: String,
    /// The file as Godot wrote it.
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) uid: String,
    #[serde(default, rename = "type")]
    pub(crate) kind: String,
}

#[derive(Deserialize)]
pub(crate) struct NodeResourceFile {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) resource: String,
    #[serde(default)]
    pub(crate) property: String,
    /// The file, or empty when the property goes empty.
    #[serde(default)]
    pub(crate) file: String,
    #[serde(default, rename = "type")]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) uid: String,
    /// Whether the scene stores a value for the property now.
    #[serde(default)]
    pub(crate) stored: bool,
    #[serde(default)]
    pub(crate) order: Vec<String>,
    /// The resource file of the project that holds the slot, or empty for the scene.
    #[serde(default)]
    pub(crate) holder: String,
}

#[derive(Deserialize)]
pub(crate) struct AnimationProperties {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) node: String,
    #[serde(default)]
    pub(crate) properties: Vec<animation::PropertyChoice>,
}

#[derive(Deserialize)]
pub(crate) struct AnimationKey {
    pub(crate) request: u64,
    #[serde(default)]
    pub(crate) error: Option<String>,
    #[serde(default)]
    pub(crate) track: usize,
    #[serde(default)]
    pub(crate) key: usize,
    #[serde(default)]
    pub(crate) time: f64,
    #[serde(default)]
    pub(crate) value_kind: String,
    #[serde(default)]
    pub(crate) labels: Vec<String>,
    #[serde(default)]
    pub(crate) values: Vec<f64>,
    #[serde(default)]
    pub(crate) text: String,
    /// The arguments of a method key, as they are typed, and their names.
    #[serde(default)]
    pub(crate) arguments: String,
    #[serde(default)]
    pub(crate) hint: String,
    #[serde(default)]
    pub(crate) handle_mode: Option<i64>,
}

#[derive(Deserialize)]
pub(crate) struct CameraView {
    pub(crate) path: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Views {
    pub(crate) views: Vec<views::ViewRow>,
    pub(crate) active: usize,
    #[serde(default)]
    pub(crate) camera_view: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Selection {
    pub(crate) paths: Vec<String>,
    pub(crate) pose: Option<transform::Pose>,
    /// The last `select` Godot had received.
    pub(crate) select: u64,
    /// The click or the rectangle in the view that this answer ends.
    #[serde(default)]
    pub(crate) ends: Option<u64>,
}

#[derive(Deserialize)]
pub(crate) struct Pose {
    pub(crate) path: String,
    pub(crate) pose: transform::Pose,
    pub(crate) override_delta: Option<OverrideDelta>,
}

#[derive(Deserialize)]
pub(crate) struct GizmoStart {
    pub(crate) id: u64,
    pub(crate) path: String,
    pub(crate) pose: transform::Pose,
}

#[derive(Deserialize)]
pub(crate) struct GizmoPreview {
    pub(crate) id: u64,
    pub(crate) pose: transform::Pose,
}

#[derive(Deserialize)]
pub(crate) struct GizmoEnd {
    pub(crate) id: u64,
    pub(crate) pose: transform::Pose,
    pub(crate) cancelled: bool,
    pub(crate) override_delta: Option<OverrideDelta>,
}

#[derive(Deserialize)]
pub(crate) struct GroupStart {
    pub(crate) id: u64,
    pub(crate) poses: Vec<NodePose>,
}

#[derive(Deserialize)]
pub(crate) struct GroupEnd {
    pub(crate) id: u64,
    pub(crate) poses: Vec<NodePose>,
    pub(crate) cancelled: bool,
    pub(crate) previewed: bool,
}

#[derive(Deserialize)]
pub(crate) struct GroupRestored {
    pub(crate) poses: Vec<NodePose>,
}

#[derive(Deserialize)]
pub(crate) struct GizmoMiss {
    pub(crate) id: u64,
}

#[derive(Deserialize)]
pub(crate) struct SelectionEnd {
    pub(crate) id: u64,
    pub(crate) cancelled: bool,
}

#[derive(Deserialize)]
pub(crate) struct BoxProbe {
    pub(crate) start: [f32; 2],
    pub(crate) end: [f32; 2],
    pub(crate) size: [f32; 2],
}

#[derive(Deserialize)]
pub(crate) struct SelectionProbe {
    pub(crate) point: [f32; 2],
    pub(crate) size: [f32; 2],
}

#[derive(Deserialize)]
pub(crate) struct GizmoProbe {
    pub(crate) start: [f32; 2],
    pub(crate) end: [f32; 2],
    pub(crate) size: [f32; 2],
}

#[derive(Deserialize)]
pub(crate) struct Error {
    pub(crate) message: String,
}
