use crate::optics::{Property, PropertyValue};
use crate::transform::{Axes, Component, Pose};
use crate::system::PathText as _;
use gdsyntax::resource::{self, AstNode, Section, Value};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};

mod actions;
mod create;
mod signals;
pub use signals::Connection;
mod editable;
mod overrides;
mod instance;
pub(crate) mod inherited;
mod external;
pub use external::ExternalFile;
mod particles;
mod tree;
pub(crate) use tree::Converted;
mod sprite_frames;
mod tile_set;
pub(crate) use sprite_frames::{Clip as SpriteClip, Frame as SpriteFrame, Picture as SpritePicture, Texture as SpriteTexture};
pub(crate) use tile_set::Step;
mod delete;
mod library;
pub use library::ClipEdit;
mod duplicate;
mod names;
pub(crate) use names::free_name;
mod clipboard;
pub use clipboard::{Clip, Place};
mod order;
mod follow;
mod groups;
mod handles;
pub use groups::{Mark, group_name};
pub(crate) use handles::HandleEdit;
pub use follow::{Scenes, follow, follow_path};
mod rename;
pub(crate) use rename::checked_name;
mod reparent;
pub use reparent::TrackUse;
pub use create::NodeKind;
pub use instance::{InstancePlacement, Instanced};
pub use duplicate::duplication_roots;
pub(crate) use duplicate::{join_path, split_path};

#[derive(Clone, Copy, Debug)]
pub enum SceneOperation {
    Duplicate,
    Paste,
    /// Before or after the next sibling.
    Order,
    Rename,
    Reparent,
    Property,
    Delete,
    Create,
    Visibility,
    Optics,
    AnimationKeys,
    AnimationTracks,
    AnimationClip,
    Signal,
    /// The groups of the nodes.
    Groups,
    Lock,
    /// A click on a child takes its parent.
    GroupChildren,
    Cells,
    TileSet,
    SpriteFrames,
    Particles,
    /// A class, a root or a branch changed.
    Tree,
    /// A value written in the nodes of several scenes.
    Batch,
    /// Unsaved work found after a crash.
    Recovery,
    /// What an agent or a script asked, in one edit: see `crate::actions`.
    Actions,
}

#[derive(Deserialize)]
pub(crate) struct CanvasProperty {
    pub(crate) name: String,
    pub(crate) before: String,
    pub(crate) after: Option<String>,
}

/// What a gesture of the 2D view changed on one node.
#[derive(Deserialize)]
pub(crate) struct CanvasNode {
    path: String,
    changes: Vec<CanvasProperty>,
    order: Vec<String>,
}

/// A value of cells as a scene may hold it. `packed` is empty when only one
/// form exists, and `plain` when the array is too long for it.
#[derive(Debug, Deserialize, PartialEq)]
pub(crate) struct CellsText {
    pub(crate) plain: String,
    pub(crate) packed: String,
}

pub struct SceneChange {
    pub text: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub operation: SceneOperation,
    /// A resource file of the project the edit rewrites instead of the scene.
    pub file: Option<FileText>,
}

/// The text of a resource file of the project, `res://…tres`.
#[derive(Clone, Debug, PartialEq)]
pub struct FileText {
    pub path: String,
    pub text: String,
}

/// One edit of a resource file: its text before and after.
#[derive(Clone, Debug)]
struct FileEdit {
    path: String,
    previous: String,
    next: String,
}

/// A resource file the scene's edits have touched: saved with the scene.
#[derive(Clone)]
struct TrackedFile {
    disk: PathBuf,
    saved: String,
    text: String,
}

#[derive(Clone, Debug)]
pub struct TransformChange {
    pub path: String,
    pub before: Pose,
    pub after: Pose,
}

#[derive(Clone, Debug)]
pub enum EditKind {
    Transform {
        changes: Vec<TransformChange>,
        group: bool,
    },
    Reload {
        before: Vec<String>,
        after: Vec<String>,
        operation: SceneOperation,
    },
}

/// The key of the first line that differs, `visible` for `visible = false`.
fn first_change(before: &str, after: &str) -> Option<String> {
    let (old, new): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
    let at = old.iter().zip(&new).position(|(old, new)| old != new).unwrap_or(old.len().min(new.len()));
    // A line that is gone is in the old text, and one that came in the new one.
    let line = if new.len() < old.len() { old.get(at) } else { new.get(at) }?;
    let key = line.split_once('=')?.0.trim();
    (!key.is_empty() && !key.starts_with(['[', '"'])).then(|| key.rsplit('/').next().unwrap_or(key).to_owned())
}

impl EditKind {
    /// What the history says of an edit: the action, then the nodes.
    fn label(&self, before: &str, after: &str) -> String {
        let named = |action: &str, paths: &mut dyn Iterator<Item = &String>| {
            let paths: Vec<_> = paths.collect();
            match paths[..] {
                [] => action.to_owned(),
                [path] if path == "." => format!("{action} · racine"),
                [path] => format!("{action} · {}", path.rsplit('/').next().unwrap_or(path)),
                _ => format!("{action} · {} nœuds", paths.len()),
            }
        };
        match self {
            Self::Transform { changes, .. } => named("Transformation", &mut changes.iter().map(|change| &change.path)),
            Self::Reload { operation: SceneOperation::Groups, after: nodes, .. } => named(&groups::change_label(before, after), &mut nodes.iter()),
            Self::Reload { operation: operation @ (SceneOperation::Lock | SceneOperation::GroupChildren), .. } => groups::mark_label(*operation, before, after),
            Self::Reload { before: old, after: new, operation } => {
                let property = matches!(operation, SceneOperation::Property | SceneOperation::Optics).then(|| first_change(before, after)).flatten();
                let nodes = if matches!(operation, SceneOperation::Delete) { old } else { new };
                named(property.as_deref().unwrap_or(operation.label()), &mut nodes.iter())
            }
        }
    }
}

impl SceneOperation {
    fn label(self) -> &'static str {
        match self {
            Self::Duplicate => "Duplication",
            Self::Paste => "Collage",
            Self::Order => "Ordre",
            Self::Rename => "Renommage",
            Self::Reparent => "Changement de parent",
            Self::Property | Self::Optics => "Propriété",
            Self::Delete => "Suppression",
            Self::Create => "Création",
            Self::Visibility => "Visibilité",
            Self::AnimationKeys => "Clés d’animation",
            Self::AnimationTracks => "Pistes d’animation",
            Self::AnimationClip => "Animation",
            Self::Signal => "Signal",
            Self::Groups => "Groupes",
            Self::Lock => "Verrou",
            Self::GroupChildren => "Regroupement",
            Self::Cells => "Cellules",
            Self::Particles => "Particules",
            Self::Tree => "Arbre de scène",
            Self::TileSet => "TileSet",
            Self::SpriteFrames => "SpriteFrames",
            Self::Batch => "Modification en lot",
            Self::Recovery => "Travail récupéré",
            Self::Actions => "Actions",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Edit {
    pub kind: EditKind,
    previous_text: String,
    next_text: String,
    file: Option<FileEdit>,
    /// The nodes that took another path, before and after.
    moves: Vec<(String, String)>,
    /// The scene that each of them leaves, when several actions moved them one by one.
    scenes: Vec<String>,
    /// What the history says of it.
    label: String,
}

pub struct Document {
    path: PathBuf,
    saved: String,
    text: String,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    files: BTreeMap<String, TrackedFile>,
    /// The paths of nodes that changed since the last save: the other scenes
    /// follow them when this one is saved.
    moved: Vec<(String, String)>,
    /// A new scene that no file holds yet.
    unwritten: bool,
}

impl Edit {
    fn moved(&self, redo: bool) -> Vec<(String, String)> {
        let moves = self.moves.iter().cloned();
        if redo { moves.collect() } else { moves.rev().map(|(from, to)| (to, from)).collect() }
    }
}

impl Document {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        if path.extension().and_then(|value| value.to_str()) != Some("tscn") {
            return Err("Choisir une scène texte .tscn.".into());
        }
        let text = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let parsed = resource::parse(text.as_str());
        if parsed.has_errors() {
            return Err("Le parseur ne reconnaît pas cette scène. Le fichier est intact.".into());
        }
        Ok(Self {
            path,
            saved: text.clone(),
            text,
            undo: Vec::new(),
            redo: Vec::new(),
            files: BTreeMap::new(),
            moved: Vec::new(),
            unwritten: false,
        })
    }

    /// A new scene without any node, which has no file until it is saved.
    /// `path` is where it would be: only its folder counts.
    pub(crate) fn blank(path: PathBuf) -> Self {
        Self { path, saved: String::new(), text: String::new(), undo: Vec::new(), redo: Vec::new(), files: BTreeMap::new(), moved: Vec::new(), unwritten: true }
    }

    /// Whether the scene has no node at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub(crate) fn unwritten(&self) -> bool {
        self.unwritten
    }

    /// Whether the edits kept for undo name a file that moves, or touched one
    /// whose text changed with the move.
    pub fn mentions(&self, change: &crate::relocate::Move, linked: &[PathBuf]) -> bool {
        let edits = self.undo.iter().chain(&self.redo);
        edits.flat_map(|edit| [&edit.previous_text, &edit.next_text]).any(|text| change.mentioned(text))
            || self.files.keys().any(|path| {
                let file = Path::new(path.trim_start_matches("res://"));
                change.target(file).is_some() || linked.iter().any(|linked| linked == file)
            })
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved || self.files.values().any(|file| file.text != file.saved)
    }

    /// The resource files with edits, as they stand.
    pub fn files(&self) -> Vec<FileText> {
        self.files.iter().map(|(path, file)| FileText { path: path.clone(), text: file.text.clone() }).collect()
    }

    /// The resource files as an edit would leave them.
    pub fn files_with(&self, change: Option<&FileText>) -> Vec<FileText> {
        let mut files = self.files();
        if let Some(change) = change {
            match files.iter_mut().find(|file| file.path == change.path) {
                Some(file) => file.text.clone_from(&change.text),
                None => files.push(change.clone()),
            }
        }
        files
    }

    /// The resource files as undo, or redo, would leave them.
    pub fn history_files(&self, redo: bool) -> Vec<FileText> {
        let edit = if redo { self.redo.last() } else { self.undo.last() };
        let change = edit.and_then(|edit| edit.file.as_ref()).map(|file| FileText {
            path: file.path.clone(),
            text: if redo { file.next.clone() } else { file.previous.clone() },
        });
        self.files_with(change.as_ref())
    }

    /// Whether a resource file has edits not saved yet.
    pub fn file_changed(&self, path: &str) -> bool {
        self.files.get(path).is_some_and(|file| file.text != file.saved)
    }

    /// The resource files with edits not saved yet, as they stand.
    pub fn changed_files(&self) -> Vec<FileText> {
        self.files
            .iter()
            .filter(|(_, file)| file.text != file.saved)
            .map(|(path, file)| FileText { path: path.clone(), text: file.text.clone() })
            .collect()
    }

    /// The same files as they are saved: what is left of them when the edits are dropped.
    pub fn discarded_files(&self) -> Vec<FileText> {
        self.files
            .iter()
            .filter(|(_, file)| file.text != file.saved)
            .map(|(path, file)| FileText { path: path.clone(), text: file.saved.clone() })
            .collect()
    }

    /// The resource file the next undo, or redo, changes.
    pub fn history_file(&self, redo: bool) -> Option<&str> {
        let edit = if redo { self.redo.last() } else { self.undo.last() };
        edit.and_then(|edit| edit.file.as_ref()).map(|file| file.path.as_str())
    }

    /// Another scene saved a resource file: a version this one has no edits in follows it.
    pub fn follow_saved_file(&mut self, path: &str, text: &str) {
        if let Some(file) = self.files.get_mut(path).filter(|file| file.text == file.saved) {
            file.saved = text.to_owned();
            file.text = text.to_owned();
        }
    }

    /// The text of a resource file of the project: with its edits, or as saved.
    pub fn file_text(&self, path: &str) -> Result<String, String> {
        match self.files.get(path) {
            Some(file) => Ok(file.text.clone()),
            None => fs::read_to_string(self.file_disk(path)?).map_err(|error| error.to_string()),
        }
    }

    /// Where a `res://` text resource lives in the project of the scene.
    fn file_disk(&self, path: &str) -> Result<PathBuf, String> {
        let extension = if path.ends_with(".gd") { ".gd" } else { ".tres" };
        let disk = self.project_file(path, extension)?;
        if extension == ".gd" && disk.real().ok().as_ref() != Some(&disk) {
            return Err("Le script doit être un fichier du projet, sans lien symbolique.".into());
        }
        Ok(disk)
    }

    /// Reads a text scene of the project, such as the one an instance uses.
    fn read_scene(&self, path: &str) -> Result<String, String> {
        fs::read_to_string(self.project_file(path, ".tscn")?).map_err(|error| error.to_string())
    }

    /// Where a `res://` file with this extension lives in the project of the scene.
    fn project_file(&self, path: &str, extension: &str) -> Result<PathBuf, String> {
        let relative = path
            .strip_prefix("res://")
            .filter(|relative| relative.ends_with(extension) && !relative.split('/').any(|part| part.is_empty() || part == ".." || part == "."))
            .ok_or("Ce fichier n’est pas un fichier texte du projet.")?;
        let root = self
            .path
            .ancestors()
            .skip(1)
            .find(|directory| directory.join("project.godot").is_file())
            .ok_or("Le projet Godot de la scène est introuvable.")?;
        Ok(root.join(Path::new(relative)))
    }

    /// The same edit as `set_resource_property`, in a resource file of the
    /// project: its `[resource]`, or one of its `[sub_resource]` when `resource`
    /// names it. The scene text stays as it is.
    #[allow(clippy::too_many_arguments)]
    pub fn set_file_property(
        &self,
        file: &str,
        resource: &str,
        property: &str,
        before: Option<&str>,
        after: Option<&str>,
        order: &[String],
        selection: &[String],
    ) -> Result<Option<SceneChange>, String> {
        if before == after {
            return Ok(None);
        }
        let source = self.file_text(file)?;
        let parsed = resource::parse(&source);
        if parsed.has_errors() {
            return Err("Le parseur ne reconnaît pas ce fichier de ressource. Il reste intact.".into());
        }
        let section = if resource.is_empty() { main_resource(&source)? } else { sub_resource(&source, resource)? };
        let text = write_property(&source, &section, property, before, after, order)?;
        Ok(Some(SceneChange {
            text: self.text.clone(),
            before: selection.to_vec(),
            after: selection.to_vec(),
            operation: SceneOperation::Property,
            file: Some(FileText { path: file.to_owned(), text }),
        }))
    }

    /// Everything not saved: the scene's text and the files with edits, each
    /// after the version it started from.
    pub(crate) fn unsaved(&self) -> impl Iterator<Item = (Option<&str>, &str, &str)> {
        let scene = (self.text != self.saved).then_some((None, self.saved.as_str(), self.text.as_str()));
        let files = self.files.iter().filter(|(_, file)| file.text != file.saved);
        scene.into_iter().chain(files.map(|(path, file)| (Some(path.as_str()), file.saved.as_str(), file.text.as_str())))
    }

    /// The scene's file, when another program changed it. A deleted one stays open.
    fn disk_scene(&self) -> Option<String> {
        fs::read_to_string(&self.path).ok().filter(|text| *text != self.saved)
    }

    pub(crate) fn newer_scene(&self) -> bool {
        self.disk_scene().is_some()
    }

    pub(crate) fn scene_edited(&self) -> bool {
        self.text != self.saved
    }

    /// The text of a resource file as it is on disk.
    pub(crate) fn disk_text(&self, path: &str) -> Option<String> {
        fs::read_to_string(&self.files.get(path)?.disk).ok()
    }

    /// The resource files with edits that another program changed too.
    pub(crate) fn newer_files(&self) -> impl Iterator<Item = &str> {
        self.files.iter().filter(|(_, file)| file.text != file.saved).filter_map(|(path, file)| {
            fs::read_to_string(&file.disk).is_ok_and(|text| text != file.saved).then_some(path.as_str())
        })
    }

    /// What has no edits, or the same ones, follows the disk. The scene shown
    /// waits for the user: only an identical text is taken here.
    pub(crate) fn follow_disk(&mut self) {
        if let Some(disk) = self.disk_scene().filter(|disk| *disk == self.text) {
            self.saved = disk;
        }
        let mut followed = Vec::new();
        for (path, file) in &mut self.files {
            let Ok(disk) = fs::read_to_string(&file.disk) else { continue };
            if disk != file.saved && (file.text == file.saved || file.text == disk) {
                if file.text != disk {
                    followed.push(path.clone());
                }
                file.text.clone_from(&disk);
                file.saved = disk;
            }
        }
        self.forget_edits_of(&followed);
    }

    /// An undo must not bring back a version older than what another program wrote.
    fn forget_edits_of(&mut self, files: &[String]) {
        let of = |edit: &Edit| edit.file.as_ref().is_some_and(|file| files.contains(&file.path));
        if self.undo.iter().chain(&self.redo).any(|edit| of(edit) && edit.previous_text != edit.next_text) {
            self.undo.clear();
            self.redo.clear();
        }
        self.undo.retain(|edit| !of(edit));
        self.redo.retain(|edit| !of(edit));
    }

    /// The scene read again. Its undo goes, as in Godot. Resource files with
    /// edits keep them, unless another program changed those files too.
    pub(crate) fn reopened(&self) -> Result<Self, String> {
        let mut document = Self::open(self.path.clone())?;
        let newer: Vec<&str> = self.newer_files().collect();
        document.files = self
            .files
            .iter()
            .filter(|(path, file)| file.text != file.saved && !newer.contains(&path.as_str()))
            .map(|(path, file)| (path.clone(), file.clone()))
            .collect();
        Ok(document)
    }

    /// The same scene, with the version of the disk for these resource files.
    pub(crate) fn without_edits_of(&self, files: &[String]) -> Self {
        let mut document = Self {
            path: self.path.clone(),
            saved: self.saved.clone(),
            text: self.text.clone(),
            undo: self.undo.clone(),
            redo: self.redo.clone(),
            files: self.files.clone(),
            moved: self.moved.clone(),
            unwritten: self.unwritten,
        };
        for path in files {
            if let (Some(text), Some(file)) = (self.disk_text(path), document.files.get_mut(path)) {
                file.text.clone_from(&text);
                file.saved = text;
            }
        }
        document.forget_edits_of(files);
        document
    }

    /// The next save writes over what other programs wrote in these files.
    pub(crate) fn write_over(&mut self, listed: &dyn Fn(&str) -> bool) {
        if let Some(disk) = self.disk_scene() {
            self.saved = disk;
        }
        for (_, file) in self.files.iter_mut().filter(|(path, file)| listed(path) && file.text != file.saved) {
            if let Ok(disk) = fs::read_to_string(&file.disk) {
                file.saved = disk;
            }
        }
    }

    /// Takes back unsaved texts, as edits that undo brings back to the files'
    /// versions. Gives the number of edits. Nothing changes after an error.
    pub(crate) fn recover(&mut self, scene: Option<&str>, files: &[FileText]) -> Result<usize, String> {
        let before = self.undo.len();
        let texts = files.iter().map(|file| (self.text.clone(), Some(file.clone())));
        let changes: Vec<_> = texts.chain(scene.map(|text| (text.to_owned(), None))).collect();
        for (text, file) in changes {
            let change = SceneChange { text, before: Vec::new(), after: Vec::new(), operation: SceneOperation::Recovery, file };
            if let Err(error) = self.commit_reload(change) {
                while self.undo.len() > before {
                    self.undo();
                }
                return Err(error);
            }
        }
        Ok(self.undo.len() - before)
    }

    /// The scene text as it stands, with the edits not yet saved.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many edits can be undone and redone: it changes with every edit.
    pub fn history_place(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Every edit from the first one, undone ones included, and how many are done.
    pub fn steps(&self) -> (Vec<String>, usize) {
        (self.undo.iter().chain(self.redo.iter().rev()).map(|edit| edit.label.clone()).collect(), self.undo.len())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The res:// path of a node's script, when it is a file of the project.
    pub fn node_script(&self, path: &str) -> Option<String> {
        let node = find_scene_node(&self.text, path).ok()?;
        let value = node.properties().find(|entry| entry.key() == "script")?.value()?.syntax().text().to_string();
        let id = value.strip_prefix("ExtResource(\"")?.strip_suffix("\")")?;
        resource::parse(&self.text)
            .file()
            .sections()
            .find(|section| section.name().as_deref() == Some("ext_resource") && section.field_str("id").as_deref() == Some(id))?
            .field_str("path")
    }

    pub fn editable(&self, path: &str, component: Component) -> bool {
        self.node_section(&self.text, path).is_ok_and(|(_, node)| transform_items(&node, component).is_ok())
    }

    /// The section that holds a node's own properties: a local node, the root of
    /// an instance, or a child of an editable instance, whose override section
    /// the text gets if it has none yet.
    fn node_section(&self, text: &str, path: &str) -> Result<(String, Section), String> {
        match scene_node(text, path) {
            Ok(section) => Ok((text.to_owned(), section)),
            Err(error) => {
                let read = |file: &str| self.read_scene(file);
                if !overrides::is_overridable(text, path, &read) {
                    return Err(error);
                }
                let text = overrides::with_section(text, path, &read)?;
                let section = resource::parse(&text)
                    .file()
                    .sections()
                    .find(|section| scene_node_path(section).as_deref() == Some(path))
                    .ok_or("La section du nœud a disparu.")?;
                Ok((text, section))
            }
        }
    }

    /// Whether a node is the root of an instance of another scene.
    pub fn is_instance_root(&self, path: &str) -> bool {
        editable::is_instance_root(&self.text, path)
    }

    /// Whether the children of an instance are editable in this scene.
    pub fn editable_children(&self, path: &str) -> bool {
        editable::roots(&self.text).iter().any(|root| root == path)
    }

    /// Makes the children of an instance editable, or not, as Godot saves it.
    pub fn set_editable_children(&self, path: &str, on: bool) -> Result<Option<SceneChange>, String> {
        let text = editable::toggle(&self.text, path, on)?;
        if text == self.text {
            return Ok(None);
        }
        let selection = vec![path.to_owned()];
        Ok(Some(SceneChange { text, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None }))
    }

    pub fn inspector_permissions(&self, path: &str) -> ([bool; 3], bool) {
        let Ok((_, node)) = self.node_section(&self.text, path) else {
            return ([false; 3], false);
        };
        (
            Component::ALL.map(|component| transform_items(&node, component).is_ok()),
            visibility_value(&node).is_ok(),
        )
    }

    pub fn set_visibility(&self, path: &str, visible: bool) -> Result<Option<SceneChange>, String> {
        let (mut text, node) = self.node_section(&self.text, path)?;
        let existing = visibility_value(&node)?;
        if existing
            .as_ref()
            .is_some_and(|value| value.syntax().text().to_string() == visible.to_string())
            || (existing.is_none() && visible)
        {
            return Ok(None);
        }
        let read = |file: &str| self.read_scene(file);
        let inherited = scene_node(&self.text, path).is_err();
        match existing {
            // A child of an instance shown again as its scene shows it: the override goes.
            Some(_) if visible && inherited && overrides::base_value(&self.text, path, "visible", &read).is_none() => {
                let property = node.properties().find(|property| property.key() == "visible").ok_or("Visibilité introuvable.")?;
                let range = span(&property);
                let end = text[range.end..].find('\n').map_or(text.len(), |offset| range.end + offset + 1);
                text.replace_range(range.start..end, "");
                text = overrides::without_empty(&text, path, &read);
            }
            Some(value) => text.replace_range(span(&value), if visible { "true" } else { "false" }),
            None => insert_property(&mut text, &node, "visible = false")?,
        }
        let selection = vec![path.to_owned()];
        Ok(Some(SceneChange {
            text,
            before: selection.clone(),
            after: selection,
            operation: SceneOperation::Visibility,
            file: None,
        }))
    }

    pub fn editable_optics(
        &self,
        path: &str,
        properties: &[(Property, PropertyValue)],
    ) -> HashSet<Property> {
        let Ok(node) = scene_node(&self.text, path) else {
            return HashSet::new();
        };
        properties
            .iter()
            .filter_map(|&(property, value)| {
                optic_value(&node, property, value)
                    .is_ok()
                    .then_some(property)
            })
            .collect()
    }

    pub fn set_optic(
        &self,
        path: &str,
        property: Property,
        value: PropertyValue,
    ) -> Result<SceneChange, String> {
        let node = scene_node(&self.text, path)?;
        let existing = optic_value(&node, property, value)?;
        let replacement = property.source(value)?;
        let mut text = self.text.clone();
        if let Some(existing) = existing {
            text.replace_range(span(&existing), &replacement);
        } else {
            insert_property(
                &mut text,
                &node,
                &format!("{} = {replacement}", property.key()),
            )?;
        }
        let selection = vec![path.to_owned()];
        Ok(SceneChange {
            text,
            before: selection.clone(),
            after: selection,
            operation: SceneOperation::Optics,
            file: None,
        })
    }

    /// Writes one node property as Godot reported it. `None` means the scene
    /// omits the line because the value is the default. The current line must
    /// be exactly `before`. A new line goes before the next property of
    /// `order`, Godot's order of the stored properties.
    pub fn set_node_property(
        &self,
        path: &str,
        property: &str,
        before: Option<&str>,
        after: Option<&str>,
        order: &[String],
        node_paths: Option<&[String]>,
    ) -> Result<Option<SceneChange>, String> {
        if before == after {
            return Ok(None);
        }
        let (source, node) = self.node_section(&self.text, path)?;
        let mut text = write_property(&source, &node, property, before, after, order)?;
        if let Some(names) = node_paths {
            text = set_node_paths(&text, path, names)?;
        }
        let read = |file: &str| self.read_scene(file);
        let text = overrides::without_empty(&text, path, &read);
        let selection = vec![path.to_owned()];
        Ok(Some(SceneChange { text, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None }))
    }

    /// Applies a direct 2D gesture as one history entry, including every offset
    /// Godot adjusts when a control changes its anchors or rectangle.
    pub(crate) fn set_canvas_properties(
        &self,
        nodes: &[CanvasNode],
        selection: &[String],
    ) -> Result<SceneChange, String> {
        let mut text = self.text.clone();
        for (CanvasNode { path, order, .. }, change) in nodes.iter().flat_map(|node| node.changes.iter().map(move |change| (node, change))) {
            let node = find_scene_node(&text, path)?;
            let previous = node.properties().find(|entry| entry.key() == change.name)
                .map(|entry| entry.value().ok_or("Valeur illisible.").map(|value| value.syntax().text().to_string()))
                .transpose()?;
            if previous.as_ref().is_some_and(|value| value != &change.before) {
                return Err("La valeur du fichier diffère de celle que Godot a chargée. Le nœud reste intact.".into());
            }
            text = write_property(&text, &node, &change.name, previous.as_deref(), change.after.as_deref(), order)?;
        }
        let selection = selection.to_vec();
        Ok(SceneChange { text, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None })
    }

    /// Writes the cells of a TileMapLayer or a GridMap after a stroke. As Godot
    /// does, a long array goes in base64 and makes the scene `format=4`, where
    /// every array of bytes is written so.
    pub(crate) fn set_cells(
        &self,
        path: &str,
        property: &str,
        before: Option<&CellsText>,
        after: Option<&CellsText>,
        order: &[String],
    ) -> Result<Option<SceneChange>, String> {
        let (_, node) = self.node_section(&self.text, path)?;
        let current = node.properties().find(|entry| entry.key() == property).and_then(|entry| entry.value()).map(|value| value.syntax().text().to_string());
        // The file may hold either form: `set_node_property` refuses any other.
        let before = before.map(|before| if current.as_deref() == Some(before.packed.as_str()) { &before.packed } else { &before.plain });
        let header = self.text.lines().next().unwrap_or_default();
        let packs = after.is_some_and(|after| !after.packed.is_empty() && (after.plain.is_empty() || header.contains("format=4")));
        let after = after.map(|after| if packs { after.packed.as_str() } else { after.plain.as_str() });
        let Some(mut change) = self.set_node_property(path, property, before.map(String::as_str), after, order, None)? else { return Ok(None) };
        if packs && let Some(at) = header.find("format=3") {
            change.text.replace_range(at..at + "format=3".len(), "format=4");
        }
        change.operation = SceneOperation::Cells;
        Ok(Some(change))
    }

    /// The same edit inside a resource the scene embeds, `[sub_resource id=…]`.
    /// Every node that shares the resource changes with it, as in Godot.
    pub fn set_resource_property(
        &self,
        resource: &str,
        property: &str,
        before: Option<&str>,
        after: Option<&str>,
        order: &[String],
        selection: &[String],
    ) -> Result<Option<SceneChange>, String> {
        if before == after {
            return Ok(None);
        }
        let section = sub_resource(&self.text, resource)?;
        let text = write_property(&self.text, &section, property, before, after, order)?;
        Ok(Some(SceneChange { text, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::Property, file: None }))
    }

    /// Writes a change of a TileSet, in the scene or in its resource file, as
    /// one history entry.
    pub(crate) fn edit_tile_set(&self, file: &str, set: &str, steps: &[tile_set::Step], selection: &[String]) -> Result<Option<SceneChange>, String> {
        let source = if file.is_empty() { self.text.clone() } else { self.file_source(file)? };
        let text = tile_set::apply(&source, set, steps)?;
        Ok((text != source).then(|| {
            let mut change = if file.is_empty() {
                SceneChange { text, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::TileSet, file: None }
            } else {
                self.file_change(file, text, selection)
            };
            change.operation = SceneOperation::TileSet;
            change
        }))
    }

    /// Writes several lines of one embedded resource, or of a resource file,
    /// as one history entry: the points of a curve or of a gradient, or a shader
    /// parameter. A line the file leaves out stands for the value Godot loaded.
    pub(crate) fn set_resource_lines(
        &self,
        file: &str,
        resource: &str,
        changes: &[CanvasProperty],
        order: &[String],
        selection: &[String],
    ) -> Result<Option<SceneChange>, String> {
        let source = if file.is_empty() { self.text.clone() } else { self.file_source(file)? };
        let mut text = source.clone();
        for change in changes {
            let section = if resource.is_empty() { main_resource(&text)? } else { sub_resource(&text, resource)? };
            let stored = section.properties().find(|entry| entry.key() == change.name)
                .map(|entry| entry.value().ok_or("Valeur illisible.").map(|value| value.syntax().text().to_string()))
                .transpose()?;
            if stored.as_ref().is_some_and(|value| value != &change.before) {
                return Err("La valeur du fichier diffère de celle que Godot a chargée. La ressource reste intacte.".into());
            }
            // The default Godot loaded for a line the file leaves out stays out.
            if stored.is_none() && change.after.as_ref() == Some(&change.before) {
                continue;
            }
            text = write_property(&text, &section, &change.name, stored.as_deref(), change.after.as_deref(), order)?;
        }
        Ok((text != source).then(|| {
            if file.is_empty() {
                SceneChange { text, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::Property, file: None }
            } else {
                self.file_change(file, text, selection)
            }
        }))
    }

    /// Puts a new embedded resource in a slot of a node, or of a resource it embeds, and gives
    /// its id. The new section goes before the first section that uses it, where Godot expects it.
    /// `stored` is whether Godot loaded a value from the scene: it goes, with what it alone used.
    pub fn new_sub_resource(
        &self,
        path: &str,
        owner: &str,
        property: &str,
        class: &str,
        stored: bool,
        order: &[String],
    ) -> Result<(SceneChange, String), String> {
        let (text, id) = plan_new_sub_resource(&self.text, path, owner, property, class, stored, order)?;
        let selection = vec![path.to_owned()];
        Ok((SceneChange { text, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None }, id))
    }

    /// The same in a resource file of the project: its `[resource]`, or one of
    /// its sub-resources when `owner` names it.
    #[allow(clippy::too_many_arguments)]
    pub fn new_file_sub_resource(
        &self,
        holder: &str,
        owner: &str,
        property: &str,
        class: &str,
        stored: bool,
        order: &[String],
        selection: &[String],
    ) -> Result<(SceneChange, String), String> {
        let (text, id) = plan_new_sub_resource(&self.file_source(holder)?, "", owner, property, class, stored, order)?;
        Ok((self.file_change(holder, text, selection), id))
    }

    /// Puts a file of the project in a property of a resource file, or empties it.
    #[allow(clippy::too_many_arguments)]
    pub fn set_file_resource_file(
        &self,
        holder: &str,
        owner: &str,
        property: &str,
        file: Option<&ExternalFile>,
        stored: bool,
        order: &[String],
        selection: &[String],
    ) -> Result<SceneChange, String> {
        let change = external::plan(&self.file_source(holder)?, "", owner, property, file, stored, order)?;
        Ok(self.file_change(holder, change.text, selection))
    }

    /// The text of a resource file to edit, which the parser must read.
    fn file_source(&self, holder: &str) -> Result<String, String> {
        let source = self.file_text(holder)?;
        if resource::parse(&source).has_errors() {
            return Err("Le parseur ne reconnaît pas ce fichier de ressource. Il reste intact.".into());
        }
        Ok(source)
    }

    /// An edit of a resource file only: the scene stays as it is.
    fn file_change(&self, holder: &str, text: String, selection: &[String]) -> SceneChange {
        SceneChange {
            text: self.text.clone(),
            before: selection.to_vec(),
            after: selection.to_vec(),
            operation: SceneOperation::Property,
            file: Some(FileText { path: holder.to_owned(), text }),
        }
    }

    /// Puts a resource file of the project in a property of a node or of an
    /// embedded resource, or empties the property, as Godot would save it.
    pub fn set_resource_file(
        &self,
        path: &str,
        owner: &str,
        property: &str,
        file: Option<&ExternalFile>,
        stored: bool,
        order: &[String],
    ) -> Result<SceneChange, String> {
        external::plan(&self.text, path, owner, property, file, stored, order)
    }

    /// Every use of an embedded resource names a file of the project instead.
    pub fn save_resource_as(&self, path: &str, embedded: &str, file: &ExternalFile) -> Result<SceneChange, String> {
        external::save_as(&self.text, path, embedded, file)
    }

    /// One property gets its own copy of an embedded resource others share.
    pub fn make_resource_unique(&self, path: &str, owner: &str, property: &str, embedded: &str, order: &[String]) -> Result<SceneChange, String> {
        external::make_unique(&self.text, path, owner, property, embedded, order)
    }

    /// Makes a change of an animation that uses files, such as sounds. The texts
    /// from Godot name them `ExtResource("res://…")`: `edit` gets a function that
    /// puts the ids of the scene. A new file gets its line, and what the change
    /// leaves unused goes.
    pub fn with_files(
        &mut self,
        files: &[ExternalFile],
        texts: &[&str],
        edit: impl FnOnce(&Self, &dyn Fn(&str) -> String) -> Result<SceneChange, String>,
    ) -> Result<SceneChange, String> {
        let mut source = self.text.clone();
        let (mut names, mut added) = (Vec::new(), Vec::new());
        for file in files {
            let (text, id, new) = external::declare(&source, file)?;
            source = text;
            names.push((format!("ExtResource(\"{}\")", file.path), format!("ExtResource(\"{id}\")")));
            added.extend(new.then_some(id));
        }
        let translate = |text: &str| names.iter().fold(text.to_owned(), |text, (path, id)| text.replace(path, id));
        let original = std::mem::replace(&mut self.text, source);
        let result = edit(self, &translate);
        self.text = original;
        let mut change = result?;
        for id in added {
            // Declared, then not kept by the change.
            if change.text.contains(&format!("ExtResource(\"{id}\")")) {
                change.text = external::place_external(change.text, &id)?;
            } else {
                change.text = external::drop_unused(change.text, &format!("ExtResource(\"{id}\")"));
            }
        }
        for text in texts {
            change.text = external::drop_unused(change.text, &translate(text));
        }
        Ok(change)
    }

    /// Whether a built-in Animation of this scene can take key edits.
    pub fn animation_editable(&self, resource: &str) -> bool {
        animation_section(&self.text, resource).is_ok()
    }

    /// Replaces the keys of one or more tracks in one change. Each `before`
    /// must be exactly what Godot writes for the current keys, so a file Godot
    /// would read differently stays untouched.
    pub fn set_animation_keys(
        &self,
        resource: &str,
        edits: &[(usize, &str, &str)],
        selection: &[String],
    ) -> Result<SceneChange, String> {
        let section = animation_section(&self.text, resource)?;
        let mut ranges = Vec::new();
        for (track, before, after) in edits {
            let key = format!("tracks/{track}/keys");
            let mut entries = section.properties().filter(|entry| entry.key() == key);
            let value = entries
                .next()
                .and_then(|entry| entry.value())
                .ok_or("Les clés de cette piste ne figurent pas dans la scène.")?;
            if entries.next().is_some() {
                return Err("Cette piste apparaît plusieurs fois dans la scène.".into());
            }
            if value.syntax().text() != *before {
                return Err(
                    "Les clés du fichier diffèrent de celles que Godot a chargées. La piste reste intacte."
                        .into(),
                );
            }
            ranges.push((span(&value), *after));
        }
        // Later ranges first, so earlier offsets stay valid.
        ranges.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        let mut text = self.text.clone();
        for (range, after) in ranges {
            text.replace_range(range, after);
        }
        Ok(SceneChange {
            text,
            before: selection.to_vec(),
            after: selection.to_vec(),
            operation: SceneOperation::AnimationKeys,
            file: None,
        })
    }

    /// Replaces every property of an animation section, for settings and names.
    /// `before` must be exactly the body Godot writes for the animation it loaded.
    pub fn set_animation_body(
        &self,
        resource: &str,
        before: &str,
        after: &str,
        selection: &[String],
    ) -> Result<SceneChange, String> {
        let section = animation_section(&self.text, resource)?;
        let properties: Vec<_> = section.properties().collect();
        let (Some(first), Some(last)) = (properties.first(), properties.last()) else {
            return Err("Cette animation n’a aucune propriété dans la scène.".into());
        };
        let start = span(first).start;
        let body = self.text[start..span(last).end].trim_end_matches(['\n', '\r']);
        if body != before {
            return Err(
                "L’animation du fichier diffère de celle que Godot a chargée. Elle reste intacte.".into(),
            );
        }
        if after.is_empty() {
            return Err("Une animation enregistrée garde au moins son nom.".into());
        }
        let mut text = self.text.clone();
        text.replace_range(start..start + body.len(), after);
        Ok(SceneChange {
            text,
            before: selection.to_vec(),
            after: selection.to_vec(),
            operation: SceneOperation::AnimationClip,
            file: None,
        })
    }

    /// Renames an animation in its library, its `resource_name` when Godot changed
    /// it, and the player's autoplay when it named this animation.
    #[allow(clippy::too_many_arguments)]
    pub fn rename_animation(
        &self,
        resource: &str,
        before: &str,
        after: &str,
        library_id: &str,
        library_name: &str,
        player: &str,
        key: &str,
        name: &str,
        selection: &[String],
    ) -> Result<SceneChange, String> {
        let text = if before == after {
            self.text.clone()
        } else {
            self.set_animation_body(resource, before, after, selection)?.text
        };
        library::plan(&text, library_id, library_name, player, ClipEdit::Rename { key, name }, selection)
    }

    /// Adds, renames or removes an animation of a library saved in the scene.
    pub fn edit_animation_library(
        &self,
        library_id: &str,
        library_name: &str,
        player: &str,
        edit: ClipEdit,
        selection: &[String],
    ) -> Result<SceneChange, String> {
        library::plan(&self.text, library_id, library_name, player, edit, selection)
    }

    /// Adds the first animation of a player that has no library yet.
    pub fn add_first_animation(
        &self,
        player: &str,
        key: &str,
        body: &str,
        selection: &[String],
    ) -> Result<SceneChange, String> {
        library::plan_first(&self.text, player, key, body, selection)
    }

    /// Replaces the whole `tracks/*` block of an animation, for edits that add,
    /// remove or renumber tracks. `before` must be exactly the block Godot writes
    /// for the tracks it loaded, one `name = value` property per entry.
    pub fn set_animation_tracks(
        &self,
        resource: &str,
        before: &str,
        after: &str,
        selection: &[String],
    ) -> Result<SceneChange, String> {
        let section = animation_section(&self.text, resource)?;
        let tracks: Vec<_> = section
            .properties()
            .filter(|entry| entry.key().starts_with("tracks/"))
            .collect();
        let mut text = self.text.clone();
        match (tracks.first(), tracks.last()) {
            (Some(first), Some(last)) => {
                let start = span(first).start;
                let block = self.text[start..span(last).end].trim_end_matches(['\n', '\r']);
                if block != before {
                    return Err(
                        "Les pistes du fichier diffèrent de celles que Godot a chargées. L’animation reste intacte."
                            .into(),
                    );
                }
                let end = start + block.len();
                if after.is_empty() {
                    // The block's own line break goes with it.
                    let start = if self.text[..start].ends_with('\n') { start - 1 } else { start };
                    text.replace_range(start..end, "");
                } else {
                    text.replace_range(start..end, after);
                }
            }
            _ => {
                if !before.is_empty() {
                    return Err("Les pistes de cette animation ne figurent pas dans la scène.".into());
                }
                let last = section
                    .properties()
                    .last()
                    .ok_or("Cette animation n’a aucune propriété dans la scène.")?;
                let end = span(&last).end;
                let end = end - self.text[span(&last).start..end].len()
                    + self.text[span(&last).start..end].trim_end_matches(['\n', '\r']).len();
                if !after.is_empty() {
                    text.insert_str(end, &format!("\n{after}"));
                }
            }
        }
        Ok(SceneChange {
            text,
            before: selection.to_vec(),
            after: selection.to_vec(),
            operation: SceneOperation::AnimationTracks,
            file: None,
        })
    }

    pub fn apply_transform(
        &mut self,
        path: &str,
        component: Component,
        before: Pose,
        after: Pose,
    ) -> Result<(), String> {
        let updated = self.moved_text(&self.text, path, component, before, after)?;
        self.record(
            updated,
            EditKind::Transform {
                changes: vec![TransformChange {
                    path: path.into(),
                    before,
                    after,
                }],
                group: false,
            },
        )
    }

    /// Keeps the text of a node that an action places. Godot only has to move it.
    pub(crate) fn commit_transform(&mut self, text: String, change: TransformChange) -> Result<(), String> {
        self.record(text, EditKind::Transform { changes: vec![change], group: false })
    }

    fn moved_text(&self, text: &str, path: &str, component: Component, before: Pose, after: Pose) -> Result<String, String> {
        let (source, node) = self.node_section(text, path)?;
        if scene_node(text, path).is_err() && !has_transform(&node) {
            // A child of an instance takes its whole transform, as Godot writes it.
            let mut text = source;
            promote_transform(&mut text, &node, after)?;
            return Ok(text);
        }
        replace_transform(&source, path, component, before, after)
    }

    pub fn editable_group(&self, paths: &[String]) -> bool {
        group_sections(&self.text, paths.iter().map(String::as_str)).is_ok()
    }

    pub fn apply_group(&mut self, changes: Vec<TransformChange>) -> Result<(), String> {
        let sections = group_sections(
            &self.text,
            changes.iter().map(|change| change.path.as_str()),
        )?;
        let mut edits = changes
            .iter()
            .map(|change| (&sections[&change.path], change))
            .collect::<Vec<_>>();
        edits.sort_unstable_by_key(|(node, _)| std::cmp::Reverse(span(*node).start));
        let mut output = self.text.clone();
        for (node, change) in edits {
            let before = change.before;
            let after = change.after;
            if before.basis == after.basis {
                replace_node_transform(&mut output, node, Component::Position, before, after)?;
            } else if let Storage::Matrix(items) = transform_items(node, Component::Rotation)? {
                replace_components(&mut output, &items[9..], &before.position, &after.position)?;
                replace_components(&mut output, &items[..9], &before.basis, &after.basis)?;
            } else {
                promote_transform(&mut output, node, after)?;
            }
        }
        self.record(
            output,
            EditKind::Transform {
                changes,
                group: true,
            },
        )
    }

    pub fn duplicate(
        &self,
        selection: &[String],
        live_paths: &[String],
    ) -> Result<SceneChange, String> {
        duplicate::plan(&self.text, selection, live_paths)
    }

    /// `scene` is this one's `res://` path.
    pub fn paste(&self, clip: &Clip, scene: &str, place: Place<'_>, selection: &[String], live_paths: &[String]) -> Result<SceneChange, String> {
        clip.paste(&self.text, scene, place, selection, live_paths)
    }

    pub fn reorder(&self, selection: &[String], up: bool) -> Result<Option<SceneChange>, String> {
        order::plan(&self.text, selection, up)
    }

    pub fn rename(
        &self,
        path: &str,
        name: &str,
        live_paths: &[String],
    ) -> Result<Option<SceneChange>, String> {
        rename::plan(&self.text, path, name, live_paths)
    }

    pub fn reparent(
        &self,
        source: &str,
        parent: &str,
        live_paths: &[String],
        before: Pose,
        after: Pose,
        tracks: &[TrackUse],
    ) -> Result<Option<SceneChange>, String> {
        reparent::plan(&self.text, source, parent, live_paths, before, after, tracks)
    }

    pub fn delete(
        &self,
        selection: &[String],
        live_paths: &[String],
    ) -> Result<SceneChange, String> {
        delete::plan(&self.text, selection, live_paths)
    }

    pub fn create_node(
        &self,
        kind: NodeKind,
        position: Axes,
        selection: &[String],
        live_paths: &[String],
    ) -> Result<SceneChange, String> {
        create::plan(&self.text, kind, position, selection, live_paths, create::Parent::Root)
    }

    pub fn create_canvas_node(
        &self,
        kind: NodeKind,
        position: Axes,
        selection: &[String],
        live_paths: &[String],
        parent: &str,
        managed: bool,
    ) -> Result<SceneChange, String> {
        create::plan(&self.text, kind, position, selection, live_paths, create::Parent::Canvas { path: parent, managed })
    }

    pub fn create_inherited_child(
        &self,
        kind: NodeKind,
        position: Axes,
        selection: &[String],
        live_paths: &[String],
        parent: inherited::ChildParent<'_>,
    ) -> Result<SceneChange, String> {
        create::plan(&self.text, kind, position, selection, live_paths, create::Parent::Inherited(parent))
    }

    /// Instances a scene of the project under a node in the open scene.
    pub fn instance_scene(
        &self,
        scene: &str,
        instanced: &Instanced,
        placement: InstancePlacement,
        selection: &[String],
        live_paths: &[String],
    ) -> Result<SceneChange, String> {
        instance::plan(&self.text, scene, instanced, placement, selection, live_paths)
    }

    pub fn commit_reload(&mut self, change: SceneChange) -> Result<(), String> {
        let file = match change.file {
            Some(file) => {
                let invalid = if file.path.ends_with(".gd") {
                    gdsyntax::parse(&file.text).has_errors()
                } else {
                    resource::parse(&file.text).has_errors()
                };
                if invalid {
                    return Err("Le fichier de ressource après édition n'est pas valide.".into());
                }
                if !self.files.contains_key(&file.path) {
                    let disk = self.file_disk(&file.path)?;
                    let saved = fs::read_to_string(&disk).map_err(|error| error.to_string())?;
                    self.files.insert(file.path.clone(), TrackedFile { disk, text: saved.clone(), saved });
                }
                let tracked = self.files.get_mut(&file.path).expect("tracked above");
                let previous = std::mem::replace(&mut tracked.text, file.text.clone());
                Some(FileEdit { path: file.path, previous, next: file.text })
            }
            None => None,
        };
        self.record_with(
            change.text,
            EditKind::Reload {
                before: change.before,
                after: change.after,
                operation: change.operation,
            },
            file,
        )
    }

    pub fn reload_history(&self, redo: bool) -> Option<(&str, &[String], SceneOperation)> {
        let edit = if redo {
            self.redo.last()?
        } else {
            self.undo.last()?
        };
        let EditKind::Reload {
            before,
            after,
            operation,
        } = &edit.kind
        else {
            return None;
        };
        Some(if redo {
            (&edit.next_text, after, *operation)
        } else {
            (&edit.previous_text, before, *operation)
        })
    }

    /// The paths nodes leave and those they take with the next undo or redo.
    pub fn renamed_by(&self, redo: bool) -> Vec<(String, String)> {
        let edit = if redo { self.redo.last() } else { self.undo.last() };
        edit.map(|edit| edit.moved(redo)).unwrap_or_default()
    }

    fn record(&mut self, updated: String, kind: EditKind) -> Result<(), String> {
        self.record_with(updated, kind, None)
    }

    fn record_with(&mut self, updated: String, kind: EditKind, file: Option<FileEdit>) -> Result<(), String> {
        if updated == self.text && file.as_ref().is_none_or(|file| file.previous == file.next) {
            return Ok(());
        }
        if resource::parse(updated.as_str()).has_errors() {
            return Err("Le texte après édition n'est pas valide.".into());
        }
        let moves = match &kind {
            EditKind::Reload { before, after, operation: SceneOperation::Reparent } => before.iter().cloned().zip(after.iter().cloned()).collect(),
            // One name after the other, the children first: their parent still has its own.
            EditKind::Reload { before, after, operation: SceneOperation::Rename } => {
                let mut moves: Vec<(String, String)> = before
                    .iter()
                    .zip(after)
                    .map(|(from, to)| (from.clone(), duplicate::join_path(duplicate::split_path(from).0, duplicate::split_path(to).1)))
                    .collect();
                moves.sort_by_key(|(from, _)| std::cmp::Reverse(from.matches('/').count()));
                moves
            }
            _ => Vec::new(),
        };
        self.note_moved(moves.clone());
        let label = kind.label(&self.text, &updated);
        self.undo.push(Edit {
            label,
            moves,
            scenes: Vec::new(),
            kind,
            previous_text: self.text.clone(),
            next_text: updated.clone(),
            file,
        });
        self.text = updated;
        self.redo.clear();
        Ok(())
    }

    pub fn undo(&mut self) -> Option<Edit> {
        let edit = self.undo.pop()?;
        self.text.clone_from(&edit.previous_text);
        if let Some(file) = &edit.file
            && let Some(tracked) = self.files.get_mut(&file.path) {
                tracked.text.clone_from(&file.previous);
            }
        self.note_moved(edit.moved(false));
        self.redo.push(edit.clone());
        Some(edit)
    }

    pub fn redo(&mut self) -> Option<Edit> {
        let edit = self.redo.pop()?;
        self.text.clone_from(&edit.next_text);
        if let Some(file) = &edit.file
            && let Some(tracked) = self.files.get_mut(&file.path) {
                tracked.text.clone_from(&file.next);
            }
        self.note_moved(edit.moved(true));
        self.undo.push(edit.clone());
        Some(edit)
    }

    /// Whether the file of the scene was deleted since it was opened.
    pub(crate) fn gone(&self) -> bool {
        !self.unwritten && !self.path.exists()
    }

    /// Writes the scene and the resource files it changed. A scene that was
    /// deleted is written again. Every other file
    /// must still hold what was opened, or nothing is written.
    pub fn save(&mut self) -> Result<bool, String> {
        if self.unwritten {
            return Err("Cette nouvelle scène n’a pas encore de fichier : affichez son onglet pour l’enregistrer.".into());
        }
        let gone = self.gone();
        if !self.dirty() && !gone {
            return Ok(false);
        }
        if !gone {
            check_saved_version(&self.path, &self.saved, "La scène")?;
        }
        self.save_files()?;
        if gone {
            // Deleted since it was opened: what is open here is all that is left of it.
            let folder = self.path.parent().ok_or("Dossier introuvable.")?;
            fs::create_dir_all(folder).and_then(|()| fs::write(&self.path, &self.text)).map_err(|error| error.to_string())?;
            self.saved.clone_from(&self.text);
        } else if self.text != self.saved {
            write_checked(&self.path, &self.saved, &self.text, "La scène")?;
            self.saved.clone_from(&self.text);
        }
        Ok(true)
    }

    /// Writes the scene in another file, which it is from now on. The first
    /// file stays as it was saved. Godot gives the copy an identifier of its own.
    pub fn save_as(&mut self, path: PathBuf, uid: &str) -> Result<(), String> {
        let folder = path.parent().ok_or("Dossier introuvable.")?;
        let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|error| error.to_string())?;
        let parsed = resource::parse(self.text.as_str());
        let old = parsed.file().sections().next().and_then(|section| section.field_str("uid"));
        let renamed = |text: &str| match &old {
            Some(old) => text.replacen(&format!("uid=\"{old}\""), &format!("uid=\"{uid}\""), 1),
            None => text.to_owned(),
        };
        let text = renamed(&self.text);
        file.write_all(text.as_bytes()).map_err(|error| error.to_string())?;
        let mode = fs::metadata(&self.path).map(|data| data.permissions());
        if let Ok(permissions) = mode {
            file.as_file().set_permissions(permissions).map_err(|error| error.to_string())?;
        }
        self.save_files()?;
        file.persist(&path).map_err(|error| error.to_string())?;
        for edit in self.undo.iter_mut().chain(&mut self.redo) {
            edit.previous_text = renamed(&edit.previous_text);
            edit.next_text = renamed(&edit.next_text);
        }
        self.saved.clone_from(&text);
        self.text = text;
        self.path = path;
        self.unwritten = false;
        // No other scene uses this new file yet.
        self.moved.clear();
        Ok(())
    }

    /// Writes the resource files the scene changed.
    fn save_files(&mut self) -> Result<(), String> {
        let changed: Vec<String> = self.files.iter().filter(|(_, file)| file.text != file.saved).map(|(path, _)| path.clone()).collect();
        for path in &changed {
            let file = &self.files[path];
            check_saved_version(&file.disk, &file.saved, "Un fichier de ressource")?;
        }
        for path in &changed {
            let file = self.files.get_mut(path).expect("listed above");
            write_checked(&file.disk, &file.saved, &file.text, "Un fichier de ressource")?;
            file.saved.clone_from(&file.text);
        }
        Ok(())
    }
}

/// Gives a script of the project to the node that a change creates.
pub(crate) fn with_script(change: SceneChange, path: &str, uid: &str) -> Result<SceneChange, String> {
    let node = change.after.first().ok_or("Le nouveau nœud est introuvable.")?;
    let (text, id, new) = external::declare(&change.text, &ExternalFile { kind: "Script", uid, path })?;
    let section = find_scene_node(&text, node)?;
    let text = write_property(&text, &section, "script", None, Some(&format!("ExtResource(\"{id}\")")), &[])?;
    let text = if new { external::place_external(text, &id)? } else { text };
    Ok(SceneChange { text, ..change })
}

/// Writes one property of any node a scene holds, as `set_node_property` does
/// for the open scene.
pub(crate) fn write_value(
    text: &str,
    path: &str,
    property: &str,
    before: Option<&str>,
    after: Option<&str>,
    order: &[String],
    read: &dyn Fn(&str) -> Result<String, String>,
) -> Result<String, String> {
    if before == after {
        return Ok(text.to_owned());
    }
    let node = find_scene_node(text, path)?;
    let text = write_property(text, &node, property, before, after, order)?;
    let text = overrides::without_empty(&text, path, read);
    if resource::parse(text.as_str()).has_errors() {
        return Err("Le texte après édition n’est pas valide.".into());
    }
    Ok(text)
}

/// Replaces a file through a temporary file in its directory, if it still
/// holds `saved`.
pub(crate) fn write_checked(path: &Path, saved: &str, text: &str, what: &str) -> Result<(), String> {
    check_saved_version(path, saved, what)?;
    let permissions = fs::metadata(path)
        .map_err(|error| error.to_string())?
        .permissions();
    let directory = path.parent().ok_or("Dossier introuvable.")?;
    let mut file =
        tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    file.as_file()
        .set_permissions(permissions)
        .map_err(|error| error.to_string())?;
    file.write_all(text.as_bytes())
        .map_err(|error| error.to_string())?;
    file.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    check_saved_version(path, saved, what)?;
    file.persist(path)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn check_saved_version(path: &Path, saved: &str, what: &str) -> Result<(), String> {
    let resolved = path
        .real()
        .map_err(|error| error.to_string())?;
    if resolved != path
        || fs::read(path).map_err(|error| error.to_string())? != saved.as_bytes()
    {
        return Err(format!("{what} a changé sur disque. Réouvrez la scène avant de sauvegarder."));
    }
    Ok(())
}

/// The text with a new embedded resource in an empty slot of a node, of an
/// embedded resource, or of a resource file's `[resource]` (empty `path` and `owner`).
/// The text with the new resource, and its id.
fn plan_new_sub_resource(source: &str, path: &str, owner: &str, property: &str, class: &str, stored: bool, order: &[String]) -> Result<(String, String), String> {
    if class.is_empty() || !class.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        return Err("Cette classe de ressource n’est pas valide.".into());
    }
    let parsed = resource::parse(source);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let id = library::new_id(&sections, class, &format!("{path}/{property}"));
    // Godot reads a sub-resource before the sections that use it.
    let user = sections
        .iter()
        .find(|section| match owner {
            "" if path.is_empty() => section.name().as_deref() == Some("resource"),
            "" => section.name().as_deref() == Some("node"),
            owner => section.name().as_deref() == Some("sub_resource") && section.field_str("id").as_deref() == Some(owner),
        })
        .ok_or("La section qui reçoit la ressource n’est pas dans la scène.")?;
    let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
    // Godot saves this line for every shader material, even at its default.
    let body = match class {
        "ShaderMaterial" => format!("render_priority = 0{newline}"),
        // A new material of 2D particles falls down, and stays flat.
        "ParticleProcessMaterial" if owner_section(source, path, owner)?.field_str("type").as_deref() == Some("GPUParticles2D") => {
            format!("particle_flag_disable_z = true{newline}gravity = Vector3(0, 98, 0){newline}")
        }
        _ => String::new(),
    };
    let block = format!("[sub_resource type=\"{class}\" id=\"{id}\"]{newline}{body}{newline}");
    let mut text = source.to_owned();
    text.insert_str(span(user).start, &block);
    let section = owner_section(&text, path, owner)?;
    // What Godot loaded, if anything: `write_property` refuses any other value.
    let before = section.properties().find(|entry| stored && entry.key() == property).and_then(|entry| entry.value()).map(|value| value.syntax().text().to_string());
    let text = write_property(&text, &section, property, before.as_deref(), Some(&format!("SubResource(\"{id}\")")), order)?;
    let text = external::place_sub_resource(text, &id)?;
    // The value it replaced may be used nowhere else now: Godot would not save it.
    Ok((before.map_or_else(|| text.clone(), |before| external::drop_unused(text.clone(), &before)), id))
}

/// The section that holds a property: a node, an embedded resource, or with
/// neither, the `[resource]` of a resource file.
fn owner_section(text: &str, path: &str, owner: &str) -> Result<Section, String> {
    match (path, owner) {
        ("", "") => main_resource(text),
        (path, "") => scene_node(text, path),
        (_, owner) => sub_resource(text, owner),
    }
}

/// The `[resource]` section of a resource file.
fn main_resource(text: &str) -> Result<Section, String> {
    let parsed = resource::parse(text);
    let mut found = parsed.file().sections().filter(|section| section.name().as_deref() == Some("resource"));
    let section = found.next().ok_or("Ce fichier n’a pas de section [resource].")?;
    if found.next().is_some() {
        return Err("Ce fichier a plusieurs sections [resource].".into());
    }
    Ok(section)
}

fn scene_node_path(section: &Section) -> Option<String> {
    if section.name().as_deref() != Some("node") {
        return None;
    }
    match (
        section.field_str("parent").as_deref(),
        section.field_str("name"),
    ) {
        (None, _) => Some(".".into()),
        (Some("."), name) => name,
        (Some(parent), Some(name)) => Some(format!("{parent}/{name}")),
        _ => None,
    }
}

fn is_local_section(section: &Section) -> bool {
    section.field("instance").is_none()
        && section.field("instance_placeholder").is_none()
        && section.field_str("type").is_some()
}

fn animation_section(text: &str, resource: &str) -> Result<Section, String> {
    let parsed = resource::parse(text);
    let mut found = parsed.file().sections().filter(|section| {
        section.name().as_deref() == Some("sub_resource")
            && section.field_str("type").as_deref() == Some("Animation")
            && section.field_str("id").as_deref() == Some(resource)
    });
    let section = found
        .next()
        .ok_or("Cette animation n’est pas enregistrée dans la scène ouverte.")?;
    if found.next().is_some() {
        return Err("Plusieurs animations portent cet identifiant.".into());
    }
    Ok(section)
}

fn sub_resource(text: &str, id: &str) -> Result<Section, String> {
    let parsed = resource::parse(text);
    let mut found = parsed
        .file()
        .sections()
        .filter(|section| section.name().as_deref() == Some("sub_resource") && section.field_str("id").as_deref() == Some(id));
    let section = found.next().ok_or("Cette ressource n’est pas enregistrée dans la scène ouverte.")?;
    if found.next().is_some() {
        return Err("Plusieurs ressources portent cet identifiant.".into());
    }
    Ok(section)
}

/// Replaces, removes or inserts one `property = value` line of a section. The
/// line must hold exactly what Godot loaded. A new line goes before the next
/// stored property in Godot's order, or at the end of the section.
fn write_property(
    source: &str,
    section: &Section,
    property: &str,
    before: Option<&str>,
    after: Option<&str>,
    order: &[String],
) -> Result<String, String> {
    let mut entries = section.properties().filter(|entry| entry.key() == property);
    let existing = entries.next();
    if entries.next().is_some() {
        return Err("Cette propriété apparaît plusieurs fois dans la section.".into());
    }
    let current = existing
        .as_ref()
        .map(|entry| entry.value().map(|value| value.syntax().text().to_string()).ok_or("Valeur illisible."))
        .transpose()?;
    if current.as_deref() != before {
        return Err("La valeur du fichier diffère de celle que Godot a chargée. Le nœud reste intact.".into());
    }
    let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
    let mut text = source.to_owned();
    match (existing, after) {
        (Some(entry), Some(after)) => {
            let value = entry.value().ok_or("Valeur illisible.")?;
            text.replace_range(span(&value), after);
        }
        (Some(entry), None) => {
            // A value may span lines, like a dictionary: the line goes up to the end of its value.
            let Range { start, end } = span(&entry);
            let end = text[end..].find('\n').map_or(text.len(), |offset| end + offset + 1);
            text.replace_range(start..end, "");
        }
        (None, Some(after)) => {
            let line = format!("{property} = {after}");
            let next = order
                .iter()
                .skip_while(|name| *name != property)
                .skip(1)
                .find_map(|name| section.properties().find(|entry| entry.key() == *name));
            match next {
                Some(entry) => text.insert_str(span(&entry).start, &format!("{line}{newline}")),
                None => insert_property(&mut text, section, &line)?,
            }
        }
        (None, None) => return Ok(text),
    }
    if resource::parse(&text).has_errors() {
        return Err("Impossible de générer une scène valide avec cette valeur.".into());
    }
    Ok(text)
}

/// The header field that lists the script variables holding nodes, which the
/// scene saves as paths: `node_paths=PackedStringArray("target")`.
fn set_node_paths(source: &str, path: &str, names: &[String]) -> Result<String, String> {
    let wanted = (!names.is_empty())
        .then(|| format!("PackedStringArray({})", names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ")));
    set_header_field(source, path, "node_paths", wanted.as_deref(), &["groups", "instance_placeholder", "instance"])
}

/// Writes or removes a field of a node's header. A new one goes before the
/// fields that Godot writes after it, `followers`.
fn set_header_field(source: &str, path: &str, name: &str, wanted: Option<&str>, followers: &[&str]) -> Result<String, String> {
    let text = write_header_field(source, &find_scene_node(source, path)?, name, wanted, followers)?;
    if resource::parse(&text).has_errors() {
        return Err("Impossible de générer une scène valide avec cette valeur.".into());
    }
    Ok(text)
}

/// The same in a section that may stand alone, without the resources it names.
fn write_header_field(source: &str, node: &Section, name: &str, wanted: Option<&str>, followers: &[&str]) -> Result<String, String> {
    let header = node.header().ok_or("En-tête de nœud introuvable.")?;
    let field = |wanted: &[&str]| header.fields().find(|field| field.name().is_some_and(|name| wanted.contains(&name.as_str())));
    let mut text = source.to_owned();
    match (field(&[name]), wanted) {
        (Some(field), Some(wanted)) => {
            let value = field.value().ok_or("Valeur illisible.")?;
            text.replace_range(span(&value), wanted);
        }
        (Some(field), None) => {
            let Range { mut start, end } = span(&field);
            while start > 0 && text.as_bytes()[start - 1] == b' ' {
                start -= 1;
            }
            text.replace_range(start..end, "");
        }
        (None, Some(wanted)) => match field(followers) {
            Some(next) => text.insert_str(span(&next).start, &format!("{name}={wanted} ")),
            None => {
                let end = span(&header).end;
                let close = text[..end].rfind(']').ok_or("En-tête de nœud illisible.")?;
                text.insert_str(close, &format!(" {name}={wanted}"));
            }
        },
        (None, None) => {}
    }
    Ok(text)
}

fn scene_node(text: &str, path: &str) -> Result<Section, String> {
    let selected = find_scene_node(text, path)?;
    // The root of an instance stores its overrides in this scene.
    if !(is_local_section(&selected) || duplicate::is_instance(&selected)) {
        return Err("Ce nœud ne peut pas être modifié directement.".into());
    }
    Ok(selected)
}

fn find_scene_node(text: &str, path: &str) -> Result<Section, String> {
    let parsed = resource::parse(text);
    let mut found = parsed
        .file()
        .sections()
        .filter(|section| scene_node_path(section).as_deref() == Some(path));
    let selected = found
        .next()
        .ok_or("Ce nœud ne figure pas dans le fichier de scène.")?;
    if found.next().is_some() {
        return Err("Le nœud apparaît plusieurs fois dans le fichier de scène.".into());
    }
    Ok(selected)
}

fn group_sections<'a>(
    text: &str,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<HashMap<String, Section>, String> {
    let mut pending = HashSet::new();
    for path in paths {
        if !pending.insert(path) {
            return Err(format!(
                "Le nœud {path} apparaît plusieurs fois dans le groupe."
            ));
        }
    }
    let parsed = resource::parse(text);
    let mut sections = HashMap::with_capacity(pending.len());
    for section in parsed.file().sections() {
        let Some(path) = scene_node_path(&section) else {
            continue;
        };
        if sections.contains_key(&path) {
            return Err(format!("Le chemin {path} est ambigu dans la scène."));
        }
        if !pending.remove(path.as_str()) {
            continue;
        }
        if !is_local_section(&section) && !duplicate::is_instance(&section) {
            return Err(format!("Le nœud {path} est hérité ou instancié."));
        }
        for component in Component::ALL {
            transform_items(&section, component)?;
        }
        sections.insert(path, section);
    }
    if !pending.is_empty() {
        return Err("Un nœud du groupe ne figure pas dans le fichier de scène.".into());
    }
    Ok(sections)
}

fn span(node: &impl AstNode) -> Range<usize> {
    let range = node.syntax().text_range();
    usize::from(range.start())..usize::from(range.end())
}

fn visibility_value(node: &Section) -> Result<Option<Value>, String> {
    let mut entries = node
        .properties()
        .filter(|property| property.key() == "visible");
    let Some(property) = entries.next() else {
        return Ok(None);
    };
    let value = property
        .value()
        .ok_or("Valeur de visibilité introuvable.")?;
    if entries.next().is_some()
        || !matches!(value.syntax().text().to_string().as_str(), "true" | "false")
    {
        return Err("Cette propriété de visibilité est en lecture seule.".into());
    }
    Ok(Some(value))
}

fn optic_value(
    node: &Section,
    property: Property,
    expected: PropertyValue,
) -> Result<Option<Value>, String> {
    let mut entries = node
        .properties()
        .filter(|entry| entry.key() == property.key());
    let Some(entry) = entries.next() else {
        return Ok(None);
    };
    let value = entry.value().ok_or("Valeur de propriété introuvable.")?;
    let supported = match expected {
        PropertyValue::Color(_) => numeric_items(value.clone(), "Color", 4).is_ok(),
        PropertyValue::Number(_) => value
            .syntax()
            .text()
            .to_string()
            .parse::<f64>()
            .is_ok_and(f64::is_finite),
        PropertyValue::Toggle(_) => {
            matches!(value.syntax().text().to_string().as_str(), "true" | "false")
        }
        PropertyValue::Projection(_) => matches!(value.as_int(), Some(0..=2)),
    };
    if entries.next().is_some() || !supported {
        return Err("Cette propriété est en lecture seule.".into());
    }
    Ok(Some(value))
}

enum Storage {
    Matrix(Vec<Value>),
    Vector(&'static str, Option<Vec<Value>>),
}

fn transform_items(node: &Section, component: Component) -> Result<Storage, String> {
    let matrix = node.property("transform");
    let alternative = [
        "basis",
        "quaternion",
        "global_transform",
        "global_position",
        "global_basis",
        "global_rotation",
        "global_rotation_degrees",
    ];
    if alternative.iter().any(|key| node.property(key).is_some()) {
        return Err("Cette représentation de la transformation est en lecture seule.".into());
    }
    let properties = ["position", "rotation", "rotation_degrees", "scale"];
    if let Some(matrix) = matrix {
        if properties.iter().any(|key| node.property(key).is_some()) {
            return Err("Cette scène mélange deux représentations de la transformation.".into());
        }
        return Ok(Storage::Matrix(numeric_items(matrix, "Transform3D", 12)?));
    }
    let property = match component {
        Component::Rotation if node.property("rotation_degrees").is_some() => {
            if node.property("rotation").is_some() {
                return Err("Cette scène contient deux représentations de la rotation.".into());
            }
            "rotation_degrees"
        }
        _ => component.key(),
    };
    let value = node.property(property);
    if component == Component::Rotation
        && let (Some(value), Some(order)) = (&value, node.property("rotation_order"))
        && span(value).start < span(&order).start
    {
        return Err("L’ordre d’Euler est déclaré après la rotation dans cette scène.".into());
    }
    let vector = value
        .map(|value| numeric_items(value, "Vector3", 3))
        .transpose()?;
    Ok(Storage::Vector(property, vector))
}

fn numeric_items(value: Value, constructor: &str, size: usize) -> Result<Vec<Value>, String> {
    let items = value.items();
    if value.constructor().as_deref() != Some(constructor)
        || items.len() != size
        || items
            .iter()
            .any(|item| numeric_value(item).is_none_or(|value| !value.is_finite()))
    {
        return Err("Cette représentation de la transformation est en lecture seule.".into());
    }
    Ok(items)
}

fn numeric_value(value: &Value) -> Option<f64> {
    value
        .as_float()
        .or_else(|| value.as_int().map(|number| number as f64))
}

fn replace_transform(
    text: &str,
    path: &str,
    component: Component,
    before: Pose,
    after: Pose,
) -> Result<String, String> {
    let node = scene_node(text, path)?;
    let mut output = text.to_owned();
    replace_node_transform(&mut output, &node, component, before, after)?;
    Ok(output)
}

fn replace_node_transform(
    output: &mut String,
    node: &Section,
    component: Component,
    before: Pose,
    after: Pose,
) -> Result<(), String> {
    match transform_items(node, component)? {
        Storage::Matrix(items) => {
            // Position edits keep the first nine tokens. Rotation and scale
            // edits keep the origin and use the exact basis Godot previewed.
            if component == Component::Position {
                replace_components(output, &items[9..], &before.position, &after.position)?;
            } else {
                replace_components(output, &items[..9], &before.basis, &after.basis)?;
            }
        }
        Storage::Vector(property, existing) => {
            if component != Component::Position
                && !keeps_other_basis_component(component, before, after)
            {
                return promote_transform(output, node, after);
            }
            replace_vector_transform(output, node, component, property, existing, before, after)?;
        }
    }
    Ok(())
}

fn replace_vector_transform(
    output: &mut String,
    node: &Section,
    component: Component,
    property: &str,
    existing: Option<Vec<Value>>,
    before: Pose,
    after: Pose,
) -> Result<(), String> {
    let axes = |pose: Pose| -> Option<Axes> {
        if property == "rotation" {
            pose.rotation
        } else {
            pose.axes(component)
        }
    };
    let old = axes(before).ok_or("Transformation initiale indisponible.")?;
    let new = axes(after).ok_or("Transformation résultante indisponible.")?;
    if let Some(items) = existing {
        replace_components(output, &items, &old, &new)?;
    } else if old != new {
        let [x, y, z] = new
            .map(serialize_number)
            .map(|number| number.ok_or("Transformation hors limites."));
        insert_property(
            output,
            node,
            &format!("{property} = Vector3({}, {}, {})", x?, y?, z?),
        )?;
    }
    Ok(())
}

fn insert_property(output: &mut String, node: &Section, property: &str) -> Result<(), String> {
    let last = match node.properties().last() {
        Some(property) => span(&property).end,
        None => span(&node.header().ok_or("En-tête de nœud introuvable.")?).end,
    };
    // Place the new property after any inline comment on the last line.
    let offset = output[last..].find('\n').map_or(output.len(), |relative| {
        let end = last + relative;
        if end > last && output.as_bytes()[end - 1] == b'\r' {
            end - 1
        } else {
            end
        }
    });
    let newline = if output.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    output.insert_str(offset, &format!("{newline}{property}"));
    Ok(())
}

/// Whether a section stores a transform of its own.
fn has_transform(node: &Section) -> bool {
    ["transform", "position", "rotation", "rotation_degrees", "scale"].iter().any(|key| node.property(key).is_some())
}

fn promote_transform(output: &mut String, node: &Section, pose: Pose) -> Result<(), String> {
    // Validate every property that the matrix will replace.
    for component in Component::ALL {
        transform_items(node, component)?;
    }
    let properties = ["position", "rotation", "rotation_degrees", "scale"];
    let ranges = node
        .properties()
        .filter(|property| properties.contains(&property.key().as_str()))
        .map(|property| {
            let value = property
                .value()
                .ok_or("Propriété de transformation sans valeur.")?;
            Ok(span(&property).start..span(&value).end)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let numbers = pose
        .basis
        .into_iter()
        .chain(pose.position)
        .map(serialize_number)
        .collect::<Option<Vec<_>>>()
        .ok_or("Transformation hors limites.")?;
    let assignment = format!("transform = Transform3D({})", numbers.join(", "));
    if let Some(first) = ranges.first() {
        for range in ranges.iter().skip(1).rev() {
            output.replace_range(range.clone(), "");
        }
        output.replace_range(first.clone(), &assignment);
    } else {
        insert_property(output, node, &assignment)?;
    }
    Ok(())
}

fn keeps_other_basis_component(component: Component, before: Pose, after: Pose) -> bool {
    let (Some(before_scale), Some(after_scale)) = (before.scale, after.scale) else {
        return false;
    };
    let approximately_equal =
        |a: f64, b: f64| (a - b).abs() <= 0.00001 * a.abs().max(b.abs()).max(1.);
    match component {
        Component::Position => true,
        Component::Rotation => before_scale
            .into_iter()
            .zip(after_scale)
            .all(|(a, b)| approximately_equal(a, b)),
        Component::Scale => {
            before
                .basis
                .iter()
                .zip(after.basis)
                .enumerate()
                .all(|(index, (a, b))| {
                    let axis = index % 3;
                    approximately_equal(a / before_scale[axis], b / after_scale[axis])
                })
        }
    }
}

fn replace_components(
    output: &mut String,
    items: &[Value],
    before: &[f64],
    after: &[f64],
) -> Result<(), String> {
    for ((slot, before), after) in items.iter().zip(before).zip(after).rev() {
        if before != after {
            let number = serialize_number(*after).ok_or("Transformation hors limites.")?;
            output.replace_range(span(slot), &number);
        }
    }
    Ok(())
}

fn serialize_number(number: f64) -> Option<String> {
    number.is_finite().then(|| {
        let single = number as f32;
        if f64::from(single) == number {
            single.to_string()
        } else {
            number.to_string()
        }
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn preview_coordinate_keeps_godots_scene_spelling() {
        // JSON.stringify(..., full_precision=true) widens the Vector3 component
        // to double. It must still be exactly representable in single precision.
        let coordinate: f64 = serde_json::from_str("18.982379913330078").unwrap();
        assert_eq!(serialize_number(coordinate).as_deref(), Some("18.98238"));
    }

    #[test]
    fn writes_inserts_and_removes_one_node_property() {
        let scene = "[gd_scene format=3]\n\n[node name=\"World\" type=\"Node3D\"]\n\n[node name=\"Floor\" type=\"MeshInstance3D\" parent=\".\"]\ncast_shadow = 0\nlayers = 3\n";
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("floor.tscn");
        fs::write(&path, scene).unwrap();
        let document = Document::open(path).unwrap();
        let order = ["cast_shadow".to_owned(), "extra_cull_margin".to_owned(), "layers".to_owned()];
        let inserted = document.set_node_property("Floor", "extra_cull_margin", None, Some("2.5"), &order, None).unwrap().unwrap();
        assert!(inserted.text.ends_with("cast_shadow = 0\nextra_cull_margin = 2.5\nlayers = 3\n"), "{}", inserted.text);
        let removed = document.set_node_property("Floor", "cast_shadow", Some("0"), None, &order, None).unwrap().unwrap();
        assert!(removed.text.ends_with("parent=\".\"]\nlayers = 3\n"), "{}", removed.text);
        let replaced = document.set_node_property("Floor", "cast_shadow", Some("0"), Some("2"), &order, None).unwrap().unwrap();
        assert!(replaced.text.contains("cast_shadow = 2\n"));
        assert!(document.set_node_property("Floor", "cast_shadow", Some("1"), Some("2"), &order, None).is_err(), "the file must match Godot");
        assert!(document.set_node_property("Floor", "cast_shadow", None, Some("2"), &order, None).is_err());
        let last = document.set_node_property(".", "editor_description", None, Some("\"Sol\""), &[], None).unwrap().unwrap();
        assert!(last.text.contains("[node name=\"World\" type=\"Node3D\"]\neditor_description = \"Sol\"\n"), "{}", last.text);
    }

    #[test]
    fn writes_node_variables_and_multiline_values_like_godot() {
        let scene = "[gd_scene format=3]\n\n[node name=\"World\" type=\"Node3D\"]\n\n[node name=\"Floor\" type=\"Node3D\" parent=\".\" unique_id=7]\nscript = ExtResource(\"1\")\nstats = {\n\"vie\": 3\n}\n\n[node name=\"Wall\" type=\"Node3D\" parent=\".\"]\n";
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("floor.tscn");
        fs::write(&path, scene.replace("script = ExtResource(\"1\")\n", "")).unwrap();
        let document = Document::open(path).unwrap();
        let order = ["target".to_owned(), "stats".to_owned()];
        let names = ["target".to_owned()];
        // A node variable adds its path and lists itself at the end of the header.
        let set = document.set_node_property("Floor", "target", None, Some("NodePath(\"../Wall\")"), &order, Some(&names)).unwrap().unwrap();
        assert!(
            set.text.contains("parent=\".\" unique_id=7 node_paths=PackedStringArray(\"target\")]\ntarget = NodePath(\"../Wall\")\nstats = {"),
            "{}",
            set.text
        );
        let document = Document { text: set.text.clone(), ..document };
        let cleared = document.set_node_property("Floor", "target", Some("NodePath(\"../Wall\")"), None, &order, Some(&[])).unwrap().unwrap();
        assert!(cleared.text.contains("parent=\".\" unique_id=7]\nstats = {"), "{}", cleared.text);
        // A dictionary spans lines: removing it removes all of them.
        let removed = document.set_node_property("Floor", "stats", Some("{\n\"vie\": 3\n}"), None, &order, None).unwrap().unwrap();
        assert!(removed.text.contains("target = NodePath(\"../Wall\")\n\n[node name=\"Wall\""), "{}", removed.text);
    }

    #[test]
    fn writes_shader_parameters_and_ramps_in_one_edit() {
        let scene = "[gd_scene format=3]\n\n[sub_resource type=\"ShaderMaterial\" id=\"M\"]\nrender_priority = 0\nshader_parameter/soft = 0.5\n\n[sub_resource type=\"Curve\" id=\"C\"]\n\n[node name=\"World\" type=\"Node3D\"]\n";
        let root = std::env::temp_dir().join(format!("workbench-lines-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("scene.tscn");
        fs::write(&path, scene).unwrap();
        let document = Document::open(path).unwrap();
        let line = |name: &str, before: &str, after: Option<&str>| CanvasProperty { name: name.into(), before: before.into(), after: after.map(Into::into) };
        let order = ["shader_parameter/tint", "shader_parameter/soft"].map(str::to_owned);
        // The scene leaves tint out; Godot loaded the shader's default.
        let change = document.set_resource_lines("", "M", &[line("shader_parameter/tint", "1.0", Some("2.0"))], &order, &[]).unwrap().unwrap();
        assert!(change.text.contains("render_priority = 0\nshader_parameter/tint = 2.0\nshader_parameter/soft = 0.5\n"), "{}", change.text);
        // It holds soft, at the shader's default.
        let change = document.set_resource_lines("", "M", &[line("shader_parameter/soft", "0.5", Some("1.0"))], &order, &[]).unwrap().unwrap();
        assert!(change.text.contains("shader_parameter/soft = 1.0\n"));
        assert!(document.set_resource_lines("", "M", &[line("shader_parameter/soft", "0.7", Some("1.0"))], &order, &[]).is_err());
        assert!(document.set_resource_lines("", "M", &[line("shader_parameter/tint", "1.0", Some("1.0"))], &order, &[]).unwrap().is_none());
        let order = ["_data", "point_count"].map(str::to_owned);
        let points = [line("_data", "[]", Some("[Vector2(0, 0), 0.0, 0.0, 0, 0]")), line("point_count", "0", Some("1"))];
        let change = document.set_resource_lines("", "C", &points, &order, &[]).unwrap().unwrap();
        assert!(change.text.contains("id=\"C\"]\n_data = [Vector2(0, 0), 0.0, 0.0, 0, 0]\npoint_count = 1\n\n[node"), "{}", change.text);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn creates_and_edits_embedded_resources() {
        let scene = "[gd_scene format=3]\n\n[sub_resource type=\"Environment\" id=\"Environment_a\"]\nbackground_mode = 2\n\n[node name=\"World\" type=\"Node3D\"]\n\n[node name=\"Floor\" type=\"MeshInstance3D\" parent=\".\"]\nlayers = 3\n";
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("floor.tscn");
        fs::write(&path, scene).unwrap();
        let document = Document::open(path).unwrap();
        let selection = ["Floor".to_owned()];
        let order = ["background_mode".to_owned(), "ambient_light_energy".to_owned()];
        let edited = document
            .set_resource_property("Environment_a", "ambient_light_energy", None, Some("2.0"), &order, &selection)
            .unwrap()
            .unwrap();
        assert!(edited.text.contains("background_mode = 2\nambient_light_energy = 2.0\n\n[node"), "{}", edited.text);
        assert!(document.set_resource_property("Missing", "x", None, Some("1"), &order, &selection).is_err());
        // A new material: its section before the first node, the node line in Godot's order.
        let order = ["material_override".to_owned(), "layers".to_owned()];
        let created = document.new_sub_resource("Floor", "", "material_override", "StandardMaterial3D", false, &order).unwrap().0;
        let id = created.text.split("[sub_resource type=\"StandardMaterial3D\" id=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
        assert!(id.starts_with("StandardMaterial3D_"), "{id}");
        assert!(
            created.text.contains(&format!("background_mode = 2\n\n[sub_resource type=\"StandardMaterial3D\" id=\"{id}\"]\n\n[node name=\"World\"")),
            "{}",
            created.text
        );
        assert!(created.text.contains(&format!("parent=\".\"]\nmaterial_override = SubResource(\"{id}\")\nlayers = 3\n")), "{}", created.text);
        // A resource inside an embedded resource goes before the one that uses it.
        let nested = document.new_sub_resource("Floor", "Environment_a", "sky", "Sky", false, &["background_mode".to_owned(), "sky".to_owned()]).unwrap().0;
        assert!(nested.text.contains("[gd_scene format=3]\n\n[sub_resource type=\"Sky\" id=\"Sky_"), "{}", nested.text);
        assert!(nested.text.contains("background_mode = 2\nsky = SubResource(\"Sky_"), "{}", nested.text);
        assert!(document.new_sub_resource("Floor", "", "material_override", "Bad\"Class", false, &order).is_err());
        // Another one in its place: the first goes, since nothing else uses it.
        let mut document = document;
        document.commit_reload(created).unwrap();
        assert!(document.new_sub_resource("Floor", "", "material_override", "ORMMaterial3D", false, &order).is_err(), "Godot did not see the material");
        let (replaced, other) = document.new_sub_resource("Floor", "", "material_override", "ORMMaterial3D", true, &order).unwrap();
        assert_eq!(replaced.text, document.text().replace("type=\"StandardMaterial3D\"", "type=\"ORMMaterial3D\"").replace(&id, &other));
    }

    #[test]
    fn writes_a_new_resource_where_godot_meets_it() {
        let scene = "[gd_scene format=3]\n\n[sub_resource type=\"BoxMesh\" id=\"Box\"]\n\n[node name=\"World\" type=\"Node3D\"]\n\n[node name=\"Cube\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = SubResource(\"Box\")\n";
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("cube.tscn");
        fs::write(&path, scene).unwrap();
        let document = Document::open(path).unwrap();
        // material_override comes before mesh, so Godot writes the material before the box.
        let order = ["material_override".to_owned(), "mesh".to_owned()];
        let created = document.new_sub_resource("Cube", "", "material_override", "StandardMaterial3D", false, &order).unwrap().0;
        let material = created.text.find("[sub_resource type=\"StandardMaterial3D\"").unwrap();
        assert!(material < created.text.find("[sub_resource type=\"BoxMesh\"").unwrap(), "{}", created.text);
        assert!(created.text.starts_with("[gd_scene format=3]\n\n[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_"), "{}", created.text);
        assert!(created.text.contains("\"]\n\n[sub_resource type=\"BoxMesh\" id=\"Box\"]\n\n[node name=\"World\""), "{}", created.text);
    }

    use super::*;

    fn pose(position: Axes) -> Pose {
        Pose {
            position,
            basis: [0., 0., 2., 0., 3., 0., -4., 0., 0.],
            rotation: Some([0., 0., 0.]),
            rotation_degrees: Some([0., 0., 0.]),
            scale: Some([4., 3., 2.]),
        }
    }

    const SCENE: &str = "[gd_scene format=3 uid=\"uid://bk46fcv2a4d5\"]\n\n[node name=\"World\" type=\"Node3D\"]\n\n[node name=\"P\" type=\"Node3D\" parent=\".\"]\ntransform = Transform3D(0, 0, 2, 0, 3, 0, -4, 0, 0, 1, 2, 3)\n";

    const ANIMATED: &str = "[gd_scene format=3]\n\n[sub_resource type=\"Animation\" id=\"3\"]\nresource_name = \"spin\"\nlength = 2.0\ntracks/0/type = \"value\"\ntracks/0/keys = {\n\"times\": PackedFloat32Array(0, 2),\n\"transitions\": PackedFloat32Array(1, 1),\n\"update\": 0,\n\"values\": [Vector3(1.5708, 6.28319, 0), Vector3(1.5708, 0, 0)]\n}\ntracks/1/type = \"position_3d\"\ntracks/1/keys = PackedFloat32Array(0, 1, 0, 0.5, 0) ; kept\n\n[node name=\"Coin\" type=\"Node3D\"]\n";

    #[test]
    fn writes_the_files_an_animation_uses_and_drops_the_others() {
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"AudioStream\" uid=\"uid://old\" path=\"res://moved.wav\" id=\"1_old\"]\n\n[sub_resource type=\"Animation\" id=\"3\"]\nresource_name = \"spin\"\ntracks/0/type = \"audio\"\ntracks/0/keys = [ExtResource(\"1_old\")]\n\n[node name=\"Coin\" type=\"Node3D\"]\nanim = SubResource(\"3\")\n";
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("coin.tscn");
        fs::write(&path, scene).unwrap();
        let mut document = Document::open(path).unwrap();
        let source = document.text().to_owned();
        let files = [ExternalFile { kind: "AudioStream", uid: "uid://old", path: "res://old.wav" }, ExternalFile { kind: "AudioStream", uid: "", path: "res://new.wav" }];
        let before = "[ExtResource(\"res://old.wav\")]";
        let mut change = |after: &str| {
            document.with_files(&files, &[before], |document, text| document.set_animation_keys("3", &[(0, &text(before), &text(after))], &[])).unwrap().text
        };
        // The file is known by its uid, and the new one keeps no line without a use.
        assert_eq!(change(before), source);
        let both = change("[ExtResource(\"res://old.wav\"), ExtResource(\"res://new.wav\")]");
        assert!(both.contains("id=\"1_old\"]\n[ext_resource type=\"AudioStream\" path=\"res://new.wav\" id=\"2_"), "{both}");
        let new = change("[ExtResource(\"res://new.wav\")]");
        assert!(!new.contains("1_old") && new.contains("path=\"res://new.wav\""), "{new}");
        assert_eq!(document.text(), source, "only the change holds the new text");
    }

    #[test]
    fn replaces_the_whole_track_block_of_one_animation() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("coin.tscn");
        let scene = "[gd_scene format=3]\n\n[sub_resource type=\"Animation\" id=\"3\"]\nresource_name = \"spin\"\nlength = 2.0\ntracks/0/type = \"position_3d\"\ntracks/0/keys = PackedFloat32Array(0, 1, 0, 0.5, 0)\ntracks/1/type = \"value\"\ntracks/1/keys = {\n\"times\": PackedFloat32Array(0)\n}\n\n[sub_resource type=\"Animation\" id=\"4\"]\nresource_name = \"empty\"\nlength = 1.0\n\n[node name=\"Coin\" type=\"Node3D\"]\n";
        fs::write(&path, scene).unwrap();
        let document = Document::open(path).unwrap();
        let block = "tracks/0/type = \"position_3d\"\ntracks/0/keys = PackedFloat32Array(0, 1, 0, 0.5, 0)\ntracks/1/type = \"value\"\ntracks/1/keys = {\n\"times\": PackedFloat32Array(0)\n}";
        let second = "tracks/0/type = \"value\"\ntracks/0/keys = {\n\"times\": PackedFloat32Array(0)\n}";
        // Removing the first track renumbers the second.
        let change = document.set_animation_tracks("3", block, second, &[]).unwrap();
        assert_eq!(change.text, scene.replace(block, second));
        // Removing every track keeps the rest of the section.
        let change = document.set_animation_tracks("3", block, "", &[]).unwrap();
        assert!(change.text.contains("length = 2.0\n\n[sub_resource type=\"Animation\" id=\"4\"]"));
        // A track added to an empty animation follows its last property.
        let change = document.set_animation_tracks("4", "", second, &[]).unwrap();
        assert!(change.text.contains(&format!("length = 1.0\n{second}\n\n[node")));
        assert!(document.set_animation_tracks("3", second, block, &[]).is_err());
        assert!(document.set_animation_tracks("4", second, "", &[]).is_err());
    }

    #[test]
    fn replaces_only_matching_animation_keys() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("coin.tscn");
        fs::write(&path, ANIMATED).unwrap();
        let mut document = Document::open(path).unwrap();
        assert!(document.animation_editable("3") && !document.animation_editable("4"));
        let multiline = "{\n\"times\": PackedFloat32Array(0, 2),\n\"transitions\": PackedFloat32Array(1, 1),\n\"update\": 0,\n\"values\": [Vector3(1.5708, 6.28319, 0), Vector3(1.5708, 0, 0)]\n}";
        let moved = multiline.replace("(0, 2)", "(0, 1.5)");
        let change = document.set_animation_keys("3", &[(0, multiline, &moved)], &[]).unwrap();
        assert_eq!(change.text, ANIMATED.replace("(0, 2)", "(0, 1.5)"));
        document.commit_reload(change).unwrap();
        let packed = "PackedFloat32Array(0, 1, 0, 0.5, 0)";
        let change = document
            .set_animation_keys("3", &[(1, packed, "PackedFloat32Array(0, 1, 0, 0.5, 0, 1, 1, 0, 1, 0)")], &[])
            .unwrap();
        assert!(change.text.contains("0, 1, 1, 0, 1, 0) ; kept\n"));
        assert!(document.set_animation_keys("3", &[(1, "PackedFloat32Array(0)", packed)], &[]).is_err());
        assert!(document.set_animation_keys("3", &[(2, packed, packed)], &[]).is_err());
        // Two tracks change together, and one stale track refuses both.
        let current = ANIMATED.replace("(0, 2)", "(0, 1.5)");
        let both = document
            .set_animation_keys("3", &[(0, &moved, multiline), (1, packed, "PackedFloat32Array()")], &[])
            .unwrap();
        assert_eq!(both.text, current.replace("(0, 1.5)", "(0, 2)").replace(packed, "PackedFloat32Array()"));
        assert!(document.set_animation_keys("3", &[(0, multiline, &moved), (1, packed, packed)], &[]).is_err());
    }

    #[test]
    fn visibility_round_trip_preserves_existing_properties_and_comments() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().real().unwrap().join("scene.tscn");
        fs::write(&path, SCENE).unwrap();
        let mut document = Document::open(path.clone()).unwrap();
        assert!(document.set_visibility("P", true).unwrap().is_none());
        let hide = document.set_visibility("P", false).unwrap().unwrap();
        document.commit_reload(hide).unwrap();
        assert!(document.save().unwrap());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{SCENE}visible = false\n")
        );
        document.undo().unwrap();
        assert_eq!(document.text, SCENE);
        document.redo().unwrap();
        assert!(document.set_visibility("P", false).unwrap().is_none());

        let original = format!("{SCENE}visible = false ; keep this comment\n");
        fs::write(&path, &original).unwrap();
        let document = Document::open(path).unwrap();
        let show = document.set_visibility("P", true).unwrap().unwrap();
        assert_eq!(
            show.text,
            original.replace("visible = false", "visible = true")
        );
    }

    #[test]
    fn edits_a_resource_file_with_its_own_history_and_saves_it_with_the_scene() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().real().unwrap();
        fs::write(root.join("project.godot"), "config_version=5\n").unwrap();
        fs::create_dir(root.join("stage")).unwrap();
        let scene = root.join("stage/scene.tscn");
        fs::write(&scene, SCENE).unwrap();
        let material = "[gd_resource type=\"StandardMaterial3D\" format=3]\n\n[sub_resource type=\"Gradient\" id=\"Gradient_a\"]\n\n[resource]\nmetallic = 1.0\n";
        fs::write(root.join("stage/sol.tres"), material).unwrap();
        let mut document = Document::open(scene.clone()).unwrap();
        let order = ["albedo_color".to_owned(), "metallic".to_owned()];
        let red = document
            .set_file_property("res://stage/sol.tres", "", "albedo_color", None, Some("Color(1, 0, 0, 1)"), &order, &["P".into()])
            .unwrap()
            .unwrap();
        assert_eq!(red.text, SCENE, "the scene stays as it is");
        let edited = material.replace("[resource]\n", "[resource]\nalbedo_color = Color(1, 0, 0, 1)\n");
        assert_eq!(red.file.as_ref().unwrap().text, edited);
        assert_eq!(document.files_with(red.file.as_ref()).len(), 1);
        document.commit_reload(red).unwrap();
        assert!(document.dirty() && document.file_text("res://stage/sol.tres").unwrap() == edited);
        // A value Godot did not load is refused, in a sub-resource of the file too.
        assert!(document.set_file_property("res://stage/sol.tres", "", "metallic", Some("0.5"), None, &order, &[]).is_err());
        let offsets = document.set_file_property("res://stage/sol.tres", "Gradient_a", "offsets", None, Some("PackedFloat32Array(0, 1)"), &[], &[]).unwrap().unwrap();
        assert!(offsets.file.unwrap().text.contains("[sub_resource type=\"Gradient\" id=\"Gradient_a\"]\noffsets = PackedFloat32Array(0, 1)\n"));
        // Only text resources inside the project.
        assert!(document.set_file_property("res://../sol.tres", "", "metallic", None, Some("0.5"), &order, &[]).is_err());
        assert!(document.set_file_property("res://stage/floor.res", "", "metallic", None, Some("0.5"), &order, &[]).is_err());

        assert_eq!(document.history_files(false)[0].text, material);
        document.undo().unwrap();
        assert!(!document.dirty());
        assert_eq!(document.history_files(true)[0].text, edited);
        document.redo().unwrap();
        assert!(document.save().unwrap());
        assert_eq!(fs::read_to_string(root.join("stage/sol.tres")).unwrap(), edited);
        assert_eq!(fs::read_to_string(&scene).unwrap(), SCENE);
        assert!(!document.dirty());

        // A deleted scene comes back with its folder, even without a change.
        fs::remove_dir_all(root.join("stage")).unwrap();
        assert!(document.gone() && document.save().unwrap() && !document.save().unwrap());
        assert_eq!(fs::read_to_string(&scene).unwrap(), SCENE);
        fs::write(root.join("stage/sol.tres"), &edited).unwrap();

        // Another file takes the scene, its history and a new identifier.
        let other = root.join("stage/other.tscn");
        document.save_as(other.clone(), "uid://new").unwrap();
        let copy = fs::read_to_string(&other).unwrap();
        assert!(copy == document.text && !document.dirty() && document.path == other);
        assert_eq!(copy.contains("uid://new"), SCENE.contains(" uid=\""));
        assert_eq!(fs::read_to_string(&scene).unwrap(), SCENE);
        document.save_as(scene.clone(), "uid://bk46fcv2a4d5").unwrap();

        // A file changed by someone else is not overwritten.
        let metal = document.set_file_property("res://stage/sol.tres", "", "metallic", Some("1.0"), Some("0.5"), &order, &[]).unwrap().unwrap();
        document.commit_reload(metal).unwrap();
        fs::write(root.join("stage/sol.tres"), material).unwrap();
        assert!(document.save().is_err());
        assert_eq!(fs::read_to_string(root.join("stage/sol.tres")).unwrap(), material);
    }

    #[test]
    fn drops_a_file_and_creates_a_resource_inside_a_resource_file() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().real().unwrap();
        fs::write(root.join("project.godot"), "config_version=5\n").unwrap();
        let scene = root.join("scene.tscn");
        fs::write(&scene, SCENE).unwrap();
        let material = "[gd_resource type=\"StandardMaterial3D\" format=3]\n\n[resource]\nmetallic = 1.0\n";
        fs::write(root.join("sol.tres"), material).unwrap();
        let document = Document::open(scene).unwrap();
        let order = ["albedo_texture".to_owned(), "metallic".to_owned(), "next_pass".to_owned()];
        let texture = ExternalFile { kind: "Texture2D", uid: "uid://tiles", path: "res://tiles.webp" };
        let dropped = document
            .set_file_resource_file("res://sol.tres", "", "albedo_texture", Some(&texture), false, &order, &["P".into()])
            .unwrap();
        assert_eq!(dropped.text, SCENE, "the scene stays as it is");
        let text = dropped.file.unwrap().text;
        assert!(
            text.contains("format=3]\n\n[ext_resource type=\"Texture2D\" uid=\"uid://tiles\" path=\"res://tiles.webp\" id="),
            "{text}"
        );
        assert!(text.contains("\n[resource]\nalbedo_texture = ExtResource(\""), "{text}");
        assert!(text.ends_with("metallic = 1.0\n"), "{text}");

        let created = document.new_file_sub_resource("res://sol.tres", "", "next_pass", "ShaderMaterial", false, &order, &[]).unwrap().0;
        let text = created.file.unwrap().text;
        assert!(text.contains("format=3]\n\n[sub_resource type=\"ShaderMaterial\" id=\""), "{text}");
        assert!(text.contains("\n[resource]\nmetallic = 1.0\nnext_pass = SubResource(\""), "{text}");
        // A file cannot hold a resource the parser cannot read.
        fs::write(root.join("broken.tres"), "[resource\n").unwrap();
        assert!(document.new_file_sub_resource("res://broken.tres", "", "next_pass", "ShaderMaterial", false, &order, &[]).is_err());
    }

    #[test]
    fn two_scenes_share_a_resource_file_one_edit_at_a_time() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().real().unwrap();
        fs::write(root.join("project.godot"), "config_version=5\n").unwrap();
        fs::write(root.join("a.tscn"), SCENE).unwrap();
        fs::write(root.join("b.tscn"), SCENE).unwrap();
        let material = "[gd_resource type=\"StandardMaterial3D\" format=3]\n\n[resource]\nmetallic = 1.0\n";
        fs::write(root.join("sol.tres"), material).unwrap();
        let mut a = Document::open(root.join("a.tscn")).unwrap();
        let mut b = Document::open(root.join("b.tscn")).unwrap();
        let half = |document: &Document, before: &str, after: &str| {
            document.set_file_property("res://sol.tres", "", "metallic", Some(before), Some(after), &[], &[]).unwrap().unwrap()
        };
        // B changes the file, then undoes it: it tracks the file without edits.
        b.commit_reload(half(&b, "1.0", "0.2")).unwrap();
        b.undo().unwrap();
        assert!(!b.file_changed("res://sol.tres") && b.history_file(true) == Some("res://sol.tres"));
        a.commit_reload(half(&a, "1.0", "0.5")).unwrap();
        assert!(a.file_changed("res://sol.tres"));
        assert_eq!(a.discarded_files(), vec![FileText { path: "res://sol.tres".into(), text: material.into() }]);
        let changed = a.changed_files();
        a.save().unwrap();
        for file in &changed {
            b.follow_saved_file(&file.path, &file.text);
        }
        // B follows the saved version, and can save over it later.
        assert_eq!(b.file_text("res://sol.tres").unwrap(), material.replace("1.0", "0.5"));
        b.commit_reload(half(&b, "0.5", "0.7")).unwrap();
        assert!(b.save().unwrap());
        assert!(fs::read_to_string(root.join("sol.tres")).unwrap().contains("metallic = 0.7"));
    }

    #[test]
    fn moves_and_hides_a_child_of_an_editable_instance_in_override_sections() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().real().unwrap();
        fs::write(root.join("project.godot"), "config_version=5\n").unwrap();
        let coin = "[gd_scene format=3]\n\n[node name=\"Coin\" type=\"Node3D\" unique_id=10]\n\n[node name=\"Circle\" type=\"Node3D\" parent=\".\" unique_id=11]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0.5, 0)\n";
        fs::write(root.join("coin.tscn"), coin).unwrap();
        let level = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"1\"]\n\n[node name=\"Level\" type=\"Node3D\"]\n\n[node name=\"Coin\" parent=\".\" unique_id=10 instance=ExtResource(\"1\")]\n";
        fs::write(root.join("level.tscn"), level).unwrap();
        let mut document = Document::open(root.join("level.tscn")).unwrap();
        // Read-only until the instance's children are editable.
        assert!(!document.editable("Coin/Circle", Component::Position) && document.set_visibility("Coin/Circle", false).is_err());
        assert!(document.is_instance_root("Coin") && !document.is_instance_root("."));
        let on = document.set_editable_children("Coin", true).unwrap().unwrap();
        document.commit_reload(on).unwrap();
        assert!(document.editable_children("Coin") && document.editable("Coin/Circle", Component::Position));
        assert_eq!(document.inspector_permissions("Coin/Circle"), ([true; 3], true));
        let mut before = pose([0., 0.5, 0.]);
        before.basis = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
        let after = Pose { position: [2., 0.5, 0.], ..before };
        document.apply_transform("Coin/Circle", Component::Position, before, after).unwrap();
        let section = "[node name=\"Circle\" parent=\"Coin\" index=\"0\" unique_id=11]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 0.5, 0)\n";
        assert!(document.text().contains(&format!("instance=ExtResource(\"1\")]\n\n{section}\n[editable path=\"Coin\"]\n")), "{}", document.text());
        // A second edit goes in the same section.
        let hidden = document.set_visibility("Coin/Circle", false).unwrap().unwrap();
        assert!(hidden.text.contains(&format!("{section}visible = false\n")), "{}", hidden.text);
        document.commit_reload(hidden).unwrap();
        let shown = document.set_visibility("Coin/Circle", true).unwrap().unwrap();
        assert!(shown.text.contains(&format!("{section}\n[editable")), "{}", shown.text);
        // Children of an instance inside the coin stay read-only, and so does the instance's own root here.
        assert!(!document.editable("Coin/Missing", Component::Position));
    }

    #[test]
    fn changes_only_translation_and_refuses_external_overwrite() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().real().unwrap().join("scene.tscn");
        fs::write(&path, SCENE).unwrap();
        let mut document = Document::open(path.clone()).unwrap();
        assert!(!document.save().unwrap());
        document
            .apply_transform(
                "P",
                Component::Position,
                pose([1., 2., 3.]),
                pose([7., 8., 9.]),
            )
            .unwrap();
        assert_eq!(document.text, SCENE.replace(", 1, 2, 3)", ", 7, 8, 9)"));
        document.undo().unwrap();
        assert!(!document.dirty());
        document.redo().unwrap();
        fs::write(&path, "external").unwrap();
        assert!(document.save().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "external");
    }

    #[test]
    fn adds_a_position_without_touching_sibling_or_instance() {
        let scene = format!("{SCENE}\n[node name=\"Local\" type=\"Node3D\" parent=\".\"]\n");
        let edited = replace_transform(
            &scene,
            "Local",
            Component::Position,
            pose([0.; 3]),
            pose([1., 0., 0.]),
        )
        .unwrap();
        assert_eq!(edited, format!("{scene}position = Vector3(1, 0, 0)\n"));
        assert!(
            replace_transform(
                &scene,
                "Missing",
                Component::Position,
                pose([0.; 3]),
                pose([1., 0., 0.])
            )
            .is_err()
        );
        let instance = scene.replace(
            "type=\"Node3D\" parent=\".\"]\n",
            "parent=\".\" instance=ExtResource(\"1\")]\n",
        );
        // The root of an instance keeps its overrides in this scene.
        let moved = replace_transform(&instance, "Local", Component::Position, pose([0.; 3]), pose([1., 0., 0.])).unwrap();
        assert!(moved.ends_with("instance=ExtResource(\"1\")]\nposition = Vector3(1, 0, 0)\n"), "{moved}");
    }
    #[test]
    fn keeps_position_tokens_when_changing_a_basis() {
        let before = pose([1., 2., 3.]);
        let after = Pose {
            basis: [0., 0., 2., 0., 3., 0., -5., 0., 0.],
            ..before
        };
        let edited = replace_transform(SCENE, "P", Component::Scale, before, after).unwrap();
        assert_eq!(edited, SCENE.replace("-4", "-5"));
    }

    #[test]
    fn updates_only_the_named_decomposed_property() {
        let scene = r#"[gd_scene format=3]
[node name="World" type="Node3D"]
position = Vector3(1, 2, 3)
rotation_degrees = Vector3(0, 0, 0)
"#;
        let before = pose([1., 2., 3.]);
        let after = Pose {
            rotation: Some([0., 0.5, 0.]),
            rotation_degrees: Some([0., 28.5, 0.]),
            ..before
        };
        let edited = replace_transform(scene, ".", Component::Rotation, before, after).unwrap();
        assert_eq!(
            edited,
            scene.replace(
                "rotation_degrees = Vector3(0, 0, 0)",
                "rotation_degrees = Vector3(0, 28.5, 0)"
            )
        );
    }
    #[test]
    fn promotes_decomposed_transform_when_world_scale_shears() {
        let scene = r#"[gd_scene format=3]
[node name="World" type="Node3D"]
position = Vector3(1, 2, 3) ; keep origin comment
rotation_degrees = Vector3(0, 0, 30) ; keep rotation comment
scale = Vector3(1, 2, 1)
visible = false
"#;
        let before = pose([1., 2., 3.]);
        let after = Pose {
            basis: [1., 0.5, 0., 0., 2., 0., 0., 0., 1.],
            rotation: None,
            rotation_degrees: None,
            scale: None,
            ..before
        };
        let edited = replace_transform(scene, ".", Component::Scale, before, after).unwrap();
        assert!(!resource::parse(&edited).has_errors());
        assert!(edited.contains(
            "transform = Transform3D(1, 0.5, 0, 0, 2, 0, 0, 0, 1, 1, 2, 3) ; keep origin comment"
        ));
        assert!(edited.contains("; keep rotation comment"));
        assert!(edited.contains("visible = false"));
        assert!(!edited.contains("rotation_degrees ="));
        assert!(!edited.contains("scale ="));
    }
    #[test]
    fn keeps_group_document_unchanged_if_a_member_cannot_be_serialized() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("group.tscn");
        let text = format!("{SCENE}\n[node name=\"Second\" type=\"Node3D\" parent=\".\"]\n");
        fs::write(&path, &text).unwrap();
        let mut document = Document::open(path).unwrap();
        let result = document.apply_group(vec![
            TransformChange {
                path: "P".into(),
                before: pose([1., 2., 3.]),
                after: pose([f64::INFINITY, 2., 3.]),
            },
            TransformChange {
                path: "Second".into(),
                before: pose([0.; 3]),
                after: pose([0., 1., 0.]),
            },
        ]);
        assert!(result.is_err());
        assert_eq!(document.text, text);
        assert!(!document.dirty() && !document.can_undo() && !document.can_redo());
    }
}
