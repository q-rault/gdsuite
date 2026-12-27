use crate::commands::{KeymapId, ProfileId};
use crate::commands::Look;
use crate::own_colors::Own;
use crate::theme::{ColorsId, Density, Mode, StyleId, TextSize};
use crate::canvas_snapping::CanvasSnapping;
use crate::daylight::Daylight;
use crate::files::places::Sort;
use crate::snapping::Snapping;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const STOCK: &str = "Godot 4.8";
pub const FOCUS: &str = "Focus 3D";

/// A layout that comes with an interface: a workspace, as Blender calls it.
/// Its changes are kept, and Réinitialiser brings back the first one.
pub struct Space {
    /// The name in the preferences.
    pub name: &'static str,
    pub label: &'static str,
    /// One of Godot's icons.
    pub icon: &'static str,
}

const fn space(name: &'static str, label: &'static str, icon: &'static str) -> Space {
    Space { name, label, icon }
}

pub const ZONES: &[Space] = &[
    space("Zones · Scène", "Scène", "3D"),
    space("Zones · Code", "Code", "Script"),
    space("Zones · Animation", "Animation", "Animation"),
    space("Zones · Débogage", "Débogage", "Debug"),
];
/// In the order of ⌘E.
pub const DUO: &[Space] = &[
    space("Duo · Vue", "Vue", "3D"),
    space("Duo · Duo", "Duo", "Panels2Alt"),
    space("Duo · Code", "Code", "Script"),
];
pub const DOCUMENTS: &[Space] = &[space("Documents", "Documents", "FileList")];
pub const LINEAR: &[Space] = &[space("Linear", "Linear", "Panels3")];
pub const OBJECT: &[Space] = &[space("Autour de l’objet", "Objet", "Object")];
const STANDARD: &[Space] = &[space(STOCK, STOCK, "Godot"), space(FOCUS, FOCUS, "3D")];

/// The layouts that come with an interface.
pub fn spaces(interface: ProfileId) -> &'static [Space] {
    match interface {
        ProfileId::Godot | ProfileId::Workbench => STANDARD,
        ProfileId::Zones => ZONES,
        ProfileId::Duo => DUO,
        ProfileId::Documents => DOCUMENTS,
        ProfileId::Linear => LINEAR,
        ProfileId::Object => OBJECT,
    }
}

/// Godot's interface and ours have layouts with the same names.
const OURS: &str = "Workbench · ";

fn space_key(interface: Option<ProfileId>, name: &str) -> String {
    if interface == Some(ProfileId::Workbench) { format!("{OURS}{name}") } else { name.to_owned() }
}

fn provided(name: &str) -> bool {
    ProfileId::ALL.into_iter().flat_map(spaces).any(|space| space.name.eq_ignore_ascii_case(name))
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    Scene,
    Files,
    Viewport,
    Inspector,
    Output,
    Animation,
    Script,
    Project,
    Import,
    Debugger,
    Export,
    Search,
    TileSet,
    SpriteFrames,
    Compare,
    Nodes,
    Shader,
    Audio,
    Groups,
    History,
}

impl Panel {
    pub const ALL: [Self; 20] = [
        Self::Scene,
        Self::Files,
        Self::Viewport,
        Self::Inspector,
        Self::Output,
        Self::Animation,
        Self::Script,
        Self::Project,
        Self::Import,
        Self::Debugger,
        Self::Export,
        Self::Search,
        Self::TileSet,
        Self::SpriteFrames,
        Self::Compare,
        Self::Nodes,
        Self::Shader,
        Self::Audio,
        Self::Groups,
        Self::History,
    ];

    /// Godot keeps these under the main area, as tabs of one bottom panel.
    pub fn bottom(self) -> bool {
        matches!(self, Self::Output | Self::Debugger | Self::Animation | Self::Search | Self::TileSet | Self::SpriteFrames | Self::Compare | Self::Nodes | Self::Shader | Self::Audio)
    }

    /// The panel this one opens beside, as a tab.
    fn home(self) -> Option<Self> {
        match self {
            Self::Groups => Some(Self::Inspector),
            Self::History => Some(Self::Files),
            _ => None,
        }
    }

    /// What a sidebar lists: where things are, not what they hold.
    pub fn sidebar(self) -> bool {
        matches!(self, Self::Scene | Self::Files | Self::Import | Self::History)
    }

    /// Godot shows these in its main area, one at a time.
    pub fn center(self) -> bool {
        matches!(self, Self::Viewport | Self::Script | Self::Project | Self::Export)
    }

    /// The panel's name in Godot's editor.
    pub fn godot_label(self) -> &'static str {
        match self {
            Self::Scene => "Scène",
            Self::Files => "Système de fichiers",
            Self::Import => "Importer",
            Self::Search => "Résultats de recherche",
            other => other.label(),
        }
    }

    /// Godot's name when it is shorter than ours, for a narrow header.
    pub fn short_label(self) -> Option<&'static str> {
        let short = self.godot_label();
        (short.chars().count() < self.label().chars().count()).then_some(short)
    }

    /// Godot's icon for the panel.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Scene => "PackedScene",
            Self::Files => "Filesystem",
            Self::Viewport => "3D",
            Self::Inspector => "EditorInspector",
            Self::Output => "Output",
            Self::Animation => "Animation",
            Self::Script => "Script",
            Self::Project => "GodotFile",
            Self::Import => "ImportCheck",
            Self::Debugger => "Debug",
            Self::Export => "PlayRemote",
            Self::Search => "Search",
            Self::TileSet => "TileSet",
            Self::SpriteFrames => "SpriteFrames",
            Self::Compare => "VcsBranches",
            Self::Nodes => "Node",
            Self::Shader => "Shader",
            Self::Audio => "AudioStreamPlayer",
            Self::Groups => "Groups",
            Self::History => "History",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Scene => "Arbre de scène",
            Self::Files => "Fichiers",
            Self::Viewport => "Vue 3D",
            Self::Inspector => "Inspecteur",
            Self::Output => "Sortie",
            Self::Animation => "Animation",
            Self::Script => "Script",
            Self::Project => "Projet",
            Self::Import => "Import",
            Self::Debugger => "Débogueur",
            Self::Export => "Export",
            Self::Search => "Recherche",
            Self::TileSet => "TileSet",
            Self::SpriteFrames => "SpriteFrames",
            Self::Compare => "Comparaison",
            Self::Nodes => "Nœuds du projet",
            Self::Shader => "Éditeur de shader",
            Self::Audio => "Audio",
            Self::Groups => "Groupes",
            Self::History => "Historique",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Before(Axis),
    Tab,
    After(Axis),
}

/// The share of the window a panel gets along one of its edges.
pub fn edge_share(axis: Axis) -> f32 {
    if axis == Axis::Vertical { 0.35 } else { 0.25 }
}

/// One half of a split.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Half {
    First,
    Second,
}

/// A side of the window, around its main area.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    /// What it shows when it has nothing yet.
    fn panels(self) -> &'static [Panel] {
        match self {
            Self::Left => &[Panel::Scene, Panel::Files],
            Self::Right => &[Panel::Inspector],
        }
    }
}

/// Dragged under this size, a side panel closes. A click opens it again.
pub const CLOSES: f32 = 72.;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Dock {
    Tabs {
        panels: Vec<Panel>,
        active: Panel,
    },
    Split {
        axis: Axis,
        fraction: f32,
        first: Box<Dock>,
        second: Box<Dock>,
        /// The half that is closed, with its panels, until it opens again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        closed: Option<Half>,
    },
}

impl Dock {
    fn panel(panel: Panel) -> Self {
        Self::Tabs {
            panels: vec![panel],
            active: panel,
        }
    }

    fn split(axis: Axis, fraction: f32, first: Self, second: Self) -> Self {
        Self::Split {
            axis,
            fraction,
            first: Box::new(first),
            second: Box::new(second),
            closed: None,
        }
    }

    /// Whether the panel is on a side that is closed.
    fn folded(&self, panel: Panel) -> bool {
        match self {
            Self::Tabs { .. } => false,
            Self::Split { first, second, closed, .. } => {
                let (half, side) = if first.contains(panel) { (Half::First, first) } else { (Half::Second, second) };
                side.contains(panel) && (*closed == Some(half) || side.folded(panel))
            }
        }
    }

    /// What the window is about: its view, or else its code. It never closes.
    fn main(&self) -> Option<Panel> {
        [Panel::Viewport, Panel::Script, Panel::Project, Panel::Export].into_iter().find(|panel| self.contains(*panel))
    }

    /// The split whose half is this side of the main area, the outermost one.
    fn side(&mut self, side: Side, main: Panel) -> Option<(&mut Self, Half)> {
        let Self::Split { axis, first, second, .. } = &*self else { return None };
        let after = second.contains(main);
        // The code beside the view is no side.
        match (*axis, side, after) {
            (Axis::Horizontal, Side::Left, true) if !first.all(Panel::center) => return Some((self, Half::First)),
            (Axis::Horizontal, Side::Right, false) if !second.all(Panel::center) => return Some((self, Half::Second)),
            _ => {}
        }
        let Self::Split { first, second, .. } = self else { return None };
        if after { second.side(side, main) } else { first.side(side, main) }
    }

    fn closed(&self) -> Option<Half> {
        if let Self::Split { closed, .. } = self { *closed } else { None }
    }

    fn project_sidebar() -> Self {
        Self::split(
            Axis::Vertical,
            0.62,
            Self::panel(Panel::Scene),
            Self::panel(Panel::Files),
        )
    }

    pub fn preset(name: &str) -> Self {
        use Panel::*;
        use Axis::{Horizontal, Vertical};
        let tabs = |panels: &[Panel]| Self::Tabs { panels: panels.to_vec(), active: panels[0] };
        match name {
            FOCUS | "Duo · Vue" => return Self::panel(Viewport),
            "Duo · Duo" => return Self::split(Horizontal, 0.5, Self::panel(Viewport), Self::panel(Script)),
            "Duo · Code" => return Self::panel(Script),
            "Zones · Scène" => {
                let side = Self::split(Vertical, 0.42, Self::panel(Scene), Self::panel(Inspector));
                return Self::split(Horizontal, 0.74, Self::split(Vertical, 0.74, Self::panel(Viewport), Self::panel(Files)), side);
            }
            "Zones · Code" => {
                let below = Self::split(Horizontal, 0.5, Self::panel(Scene), Self::panel(Inspector));
                return Self::split(Horizontal, 0.5, Self::split(Vertical, 0.6, Self::panel(Viewport), below), Self::panel(Script));
            }
            "Zones · Animation" => {
                let above = Self::split(Horizontal, 0.7, Self::panel(Viewport), Self::panel(Inspector));
                return Self::split(Vertical, 0.6, above, Self::split(Horizontal, 0.22, Self::panel(Scene), Self::panel(Animation)));
            }
            "Zones · Débogage" => {
                let below = Self::split(Horizontal, 0.6, Self::panel(Debugger), Self::panel(Output));
                return Self::split(Vertical, 0.6, Self::split(Horizontal, 0.5, Self::panel(Script), Self::panel(Viewport)), below);
            }
            "Documents" => {
                let rest = Self::split(Horizontal, 0.74, tabs(&[Viewport, Script]), Self::panel(Inspector));
                return Self::split(Horizontal, 0.2, Self::project_sidebar(), rest);
            }
            "Linear" => {
                let rest = Self::split(Horizontal, 0.74, tabs(&[Viewport, Script]), Self::panel(Inspector));
                return Self::split(Horizontal, 0.18, tabs(&[Scene, Files]), rest);
            }
            "Autour de l’objet" => {
                let rest = Self::split(Horizontal, 0.55, Self::panel(Viewport), tabs(&[Inspector, Script, Animation]));
                return Self::split(Horizontal, 0.19, Self::panel(Scene), rest);
            }
            _ => {}
        }
        Self::split(
            Axis::Horizontal,
            0.265,
            Self::project_sidebar(),
            Self::split(
                Axis::Horizontal,
                0.60,
                Self::panel(Viewport),
                Self::panel(Inspector),
            ),
        )
    }

    fn valid(&self, seen: &mut HashSet<Panel>) -> bool {
        match self {
            Self::Tabs { panels, active } => {
                panels.contains(active) && panels.iter().all(|panel| seen.insert(*panel))
            }
            Self::Split {
                fraction,
                first,
                second,
                ..
            } => (0.01..=0.99).contains(fraction) && first.valid(seen) && second.valid(seen),
        }
    }

    /// Whether every panel here answers to `test`.
    fn all(&self, test: fn(Panel) -> bool) -> bool {
        match self {
            Self::Tabs { panels, .. } => panels.iter().all(|panel| test(*panel)),
            Self::Split { first, second, .. } => first.all(test) && second.all(test),
        }
    }

    /// Whether this is Godot's center: the main area, with its bottom panels
    /// under it. Godot's bar of bottom panels goes along its lower edge.
    pub fn is_center(&self) -> bool {
        match self {
            Self::Tabs { panels, .. } => panels.iter().any(|panel| panel.center()),
            Self::Split { axis: Axis::Vertical, first, second, .. } => first.is_center() && second.all(Panel::bottom),
            Self::Split { .. } => false,
        }
    }

    pub fn has_center(&self) -> bool {
        self.is_center() || matches!(self, Self::Split { first, second, .. } if first.has_center() || second.has_center())
    }

    pub fn contains(&self, panel: Panel) -> bool {
        match self {
            Self::Tabs { panels, .. } => panels.contains(&panel),
            Self::Split { first, second, .. } => first.contains(panel) || second.contains(panel),
        }
    }

    pub fn shows(&self, panel: Panel) -> bool {
        match self {
            Self::Tabs { active, .. } => *active == panel,
            Self::Split { first, second, closed, .. } => *closed != Some(Half::First) && first.shows(panel) || *closed != Some(Half::Second) && second.shows(panel),
        }
    }

    fn remove(self, panel: Panel) -> Option<Self> {
        match self {
            Self::Tabs { mut panels, active } => {
                panels.retain(|entry| *entry != panel);
                let fallback = *panels.first()?;
                Some(Self::Tabs {
                    panels,
                    active: if active == panel { fallback } else { active },
                })
            }
            Self::Split {
                axis,
                fraction,
                first,
                second,
                closed,
            } => match (first.remove(panel), second.remove(panel)) {
                (Some(first), Some(second)) => Some(Self::Split { axis, fraction, first: Box::new(first), second: Box::new(second), closed }),
                (first, second) => first.or(second),
            },
        }
    }

    fn insert(&mut self, panel: Panel, target: Panel, placement: Placement) {
        match self {
            Self::Tabs { panels, active } if panels.contains(&target) => match placement {
                Placement::Tab => {
                    panels.push(panel);
                    *active = panel;
                }
                Placement::Before(axis) => {
                    *self = Self::split(axis, 0.5, Self::panel(panel), self.clone());
                }
                Placement::After(axis) => {
                    *self = Self::split(axis, 0.5, self.clone(), Self::panel(panel));
                }
            },
            Self::Split { first, second, closed, .. } => {
                let half = if first.contains(target) {
                    first.insert(panel, target, placement);
                    Half::First
                } else {
                    second.insert(panel, target, placement);
                    Half::Second
                };
                if *closed == Some(half) {
                    *closed = None;
                }
            }
            _ => {}
        }
    }

    /// Puts `next` where `panel` is. When `next` is already somewhere, the two trade places.
    fn replace(&mut self, panel: Panel, next: Panel) {
        let trade = |entry: Panel| if entry == panel { next } else if entry == next { panel } else { entry };
        match self {
            Self::Tabs { panels, active } => {
                panels.iter_mut().for_each(|entry| *entry = trade(*entry));
                *active = trade(*active);
            }
            Self::Split { first, second, .. } => {
                first.replace(panel, next);
                second.replace(panel, next);
            }
        }
    }

    /// The panels in the same area as this one.
    pub fn area(&self, panel: Panel) -> &[Panel] {
        match self {
            Self::Tabs { panels, .. } => if panels.contains(&panel) { panels } else { &[] },
            Self::Split { first, second, .. } => if first.contains(panel) { first.area(panel) } else { second.area(panel) },
        }
    }

    fn place_under_center(&mut self, panel: Panel) {
        if self.is_center() {
            *self = Self::split(Axis::Vertical, 0.62, self.clone(), Self::panel(panel));
        } else if let Self::Split { first, second, .. } = self {
            if first.has_center() { first.place_under_center(panel) } else { second.place_under_center(panel) }
        }
    }

    fn activate(&mut self, panel: Panel) {
        match self {
            Self::Tabs { panels, active } if panels.contains(&panel) => *active = panel,
            Self::Split { first, second, closed, .. } => {
                if closed.is_some_and(|half| if half == Half::First { first.contains(panel) } else { second.contains(panel) }) {
                    *closed = None;
                }
                first.activate(panel);
                second.activate(panel);
            }
            _ => {}
        }
    }

    /// Changes the shares of this split. The panels on the other side of the
    /// main area keep their size: the main area takes or gives the room.
    fn share_out(&mut self, main: Option<Panel>, change: impl FnOnce(&mut f32, &mut Option<Half>)) {
        let Self::Split { axis, fraction, first, second, closed } = self else { return };
        let after = main.is_some_and(|main| second.contains(main));
        let share = |fraction: f32, closed: Option<Half>| if closed.is_some() { 1. } else if after { 1. - fraction } else { fraction };
        let before = share(*fraction, *closed);
        change(fraction, closed);
        let grown = share(*fraction, *closed) / before;
        if let Some(main) = main && grown != 1. {
            if after { second.grow(*axis, grown, main) } else { first.grow(*axis, grown, main) }
        }
    }

    /// This part is now `grown` times as big: only its main area grows.
    fn grow(&mut self, along: Axis, grown: f32, main: Panel) {
        let Self::Split { axis, fraction, first, second, closed } = self else { return };
        let after = second.contains(main);
        let mut rest = grown;
        if *axis == along {
            let side = if after { *fraction } else { 1. - *fraction };
            let kept = (side / grown).clamp(0.02, 0.8);
            if closed.is_none() {
                rest = grown * (1. - kept) / (1. - side);
            }
            *fraction = if after { kept } else { 1. - kept };
        }
        if after { second.grow(along, rest, main) } else { first.grow(along, rest, main) }
    }

    /// Puts the divider `distance` points from the start of its `room`. A side
    /// that gets too small closes, and keeps the share it had for later.
    fn resize(&mut self, branch: &[bool], distance: f32, room: f32, kept: f32, main: Option<Panel>) {
        let Self::Split { first, second, .. } = self else { return };
        match branch.split_first() {
            Some((false, tail)) => first.resize(tail, distance, room, kept, main),
            Some((true, tail)) => second.resize(tail, distance, room, kept, main),
            None => {
                let closes = |dock: &Self, size: f32| size < CLOSES && !main.is_some_and(|main| dock.contains(main));
                let gone = if closes(first, distance) {
                    Some(Half::First)
                } else if closes(second, room - distance) {
                    Some(Half::Second)
                } else {
                    None
                };
                let least = CLOSES.min(room / 2.);
                self.share_out(main, |fraction, closed| {
                    *closed = gone;
                    *fraction = if gone.is_some() { kept } else { (distance.clamp(least, room - least) / room).clamp(0.01, 0.99) };
                });
            }
        }
    }

    #[cfg(test)]
    fn fraction(&self, branch: &[bool]) -> Option<f32> {
        let Self::Split { fraction, first, second, .. } = self else { return None };
        match branch.split_first() {
            Some((false, tail)) => first.fraction(tail),
            Some((true, tail)) => second.fraction(tail),
            None => Some(*fraction),
        }
    }

    fn open_half(&mut self, branch: &[bool], main: Option<Panel>) {
        let Self::Split { first, second, .. } = self else { return };
        match branch.split_first() {
            Some((false, tail)) => first.open_half(tail, main),
            Some((true, tail)) => second.open_half(tail, main),
            None => self.share_out(main, |_, closed| *closed = None),
        }
    }
}

/// Godot's docks at their first size, in points.
const GODOT_SIDE: f32 = 280.;

#[derive(Deserialize, Serialize)]
struct Preferences {
    version: u8,
    active: String,
    custom: BTreeMap<String, Option<Dock>>,
    /// The layouts that come with the interfaces, once they are changed.
    #[serde(default)]
    spaces: BTreeMap<String, Option<Dock>>,
    #[serde(default)]
    theme: ColorsId,
    /// The colors the user made, kept while others are in use.
    #[serde(default)]
    own: Own,
    #[serde(default)]
    text_size: TextSize,
    #[serde(default)]
    density: Density,
    /// Files written before the styles have none: theirs follows the interface.
    #[serde(default)]
    style: Option<StyleId>,
    #[serde(default)]
    mode: Mode,
    /// The presets the user saved.
    #[serde(default)]
    presets: BTreeMap<String, Look>,
    #[serde(default)]
    keymap: KeymapId,
    /// The look of the window. Files written before it existed have none.
    #[serde(default)]
    interface: Option<ProfileId>,
    /// Fichiers shows large pictures.
    #[serde(default)]
    large_files: bool,
    /// The 3D views show the axes of the origin.
    #[serde(default = "shown")]
    origin: bool,
    /// The 3D views show the grid of the ground.
    #[serde(default = "shown")]
    grid: bool,
    #[serde(default)]
    snapping: Snapping,
    #[serde(default)]
    canvas_snapping: CanvasSnapping,
    #[serde(default)]
    daylight: Daylight,
    /// The order of the files in Fichiers.
    #[serde(default)]
    file_sort: Sort,
    /// The classes of nodes with a star, and the last ones created.
    #[serde(default)]
    favorite_nodes: Vec<String>,
    #[serde(default)]
    recent_nodes: Vec<String>,
}

/// What Godot shows unless the user hides it.
fn shown() -> bool {
    true
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: 1,
            active: STOCK.into(),
            custom: BTreeMap::new(),
            spaces: BTreeMap::new(),
            theme: ColorsId::default(),
            own: Own::default(),
            text_size: TextSize::default(),
            density: Density::default(),
            style: None,
            mode: Mode::default(),
            presets: BTreeMap::new(),
            keymap: KeymapId::default(),
            interface: None,
            large_files: false,
            origin: true,
            grid: true,
            snapping: Snapping::default(),
            canvas_snapping: CanvasSnapping::default(),
            daylight: Daylight::default(),
            file_sort: Sort::default(),
            favorite_nodes: Vec::new(),
            recent_nodes: Vec::new(),
        }
    }
}

pub struct Layout {
    path: Option<PathBuf>,
    prefs: Preferences,
    pub dock: Option<Dock>,
}

impl Layout {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut prefs = path.as_deref().and_then(Self::read).unwrap_or_default();
        if prefs.interface.is_none() {
            // Tests have no file of preferences: they name the interface they read.
            let godot = if path.is_some() { prefs.active == STOCK } else { std::env::var("WORKBENCH_INTERFACE").is_ok_and(|name| name == "godot") };
            if godot {
                prefs.theme = ColorsId::Godot;
            }
            prefs.interface = Some(if godot { ProfileId::Godot } else { ProfileId::Workbench });
        }
        if path.is_none()
            && let Some(interface) = std::env::var("WORKBENCH_INTERFACE").ok().and_then(|name| ProfileId::parse(&name))
            && interface.modern()
        {
            prefs.interface = Some(interface);
            prefs.active = interface.parts().1.into();
        }
        if prefs.style.is_none() {
            prefs.style = Some(if prefs.interface == Some(ProfileId::Godot) { StyleId::Godot } else { StyleId::Workbench });
        }
        let dock = Self::resolve(&prefs, &prefs.active);
        Self { path, prefs, dock }
    }

    fn read(path: &Path) -> Option<Preferences> {
        let mut prefs: Preferences = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        if prefs.version != 1 {
            return None;
        }
        prefs.custom.retain(|name, dock| {
            Self::valid_name(name)
                && dock
                    .as_ref()
                    .is_none_or(|dock| dock.valid(&mut HashSet::new()))
        });
        prefs.spaces.retain(|name, dock| provided(name.strip_prefix(OURS).unwrap_or(name)) && dock.as_ref().is_none_or(|dock| dock.valid(&mut HashSet::new())));
        // A layout of another interface would not come with its own workspaces.
        let ours = prefs.interface.map_or(STANDARD, spaces).iter().any(|space| space.name == prefs.active);
        if !ours && !prefs.custom.contains_key(&prefs.active) {
            prefs.active = prefs.interface.filter(|interface| interface.modern()).map_or(STOCK, |interface| interface.parts().1).into();
        }
        Some(prefs)
    }

    fn resolve(prefs: &Preferences, name: &str) -> Option<Dock> {
        prefs
            .custom
            .get(name)
            .or_else(|| prefs.spaces.get(&space_key(prefs.interface, name)))
            .cloned()
            .unwrap_or_else(|| Some(Dock::preset(name)))
    }

    pub fn display_dock(&self, width: f32) -> Option<Dock> {
        if self.active() != STOCK
            || self.dock.as_ref() != Some(&Dock::preset(STOCK))
            || width < 720.
        {
            return self.dock.clone();
        }
        if self.interface() == ProfileId::Godot {
            let side = (GODOT_SIDE / (width - 3.)).clamp(0.18, 0.3);
            let remaining = (width - 3.) * (1. - side) - 3.;
            return Some(Dock::split(
                Axis::Horizontal,
                side,
                Dock::split(Axis::Vertical, 0.5, Dock::panel(Panel::Scene), Dock::panel(Panel::Files)),
                Dock::split(Axis::Horizontal, 1. - side * (width - 3.) / remaining, Dock::panel(Panel::Viewport), Dock::panel(Panel::Inspector)),
            ));
        }
        let usable = width - 4.;
        let tree = (width * 0.20).clamp(214., 265.);
        let inspector = (width * 0.22).clamp(236., 310.);
        let first = (tree / usable).clamp(0.18, 0.82);
        let remaining = usable * (1. - first) - 4.;
        Some(Dock::split(
            Axis::Horizontal,
            first,
            Dock::project_sidebar(),
            Dock::split(
                Axis::Horizontal,
                (1. - inspector / remaining).clamp(0.18, 0.82),
                Dock::panel(Panel::Viewport),
                Dock::panel(Panel::Inspector),
            ),
        ))
    }

    pub fn keep_display_sizes(&mut self, width: f32) {
        self.dock = self.display_dock(width);
    }

    pub fn active(&self) -> &str {
        &self.prefs.active
    }

    /// The layouts of the interface, before those the user saved.
    pub fn spaces(&self) -> &'static [Space] {
        spaces(self.interface())
    }

    /// Whether the user made the active layout.
    pub fn custom(&self) -> bool {
        !provided(self.active())
    }

    pub fn custom_names(&self) -> impl Iterator<Item = &str> {
        self.prefs.custom.keys().map(String::as_str)
    }

    pub fn select(&mut self, name: &str) -> io::Result<()> {
        self.dock = Self::resolve(&self.prefs, name);
        self.prefs.active = name.into();
        self.persist()
    }

    pub fn toggle(&mut self, panel: Panel) {
        self.dock = match self.dock.take() {
            // On a side that is closed: it opens.
            Some(mut dock) if dock.folded(panel) => {
                dock.activate(panel);
                Some(dock)
            }
            Some(dock) if dock.contains(panel) => dock.remove(panel),
            Some(dock) if self.interface().modern() => Some(self.place(dock, panel)),
            // Godot shows scripts in place of the 3D view: a tab next to it. The
            // settings of the project and its exports take the same room.
            Some(mut dock) if matches!(panel, Panel::Script | Panel::Project | Panel::Export) && dock.contains(Panel::Viewport) => {
                dock.insert(panel, Panel::Viewport, Placement::Tab);
                Some(dock)
            }
            // As are its Groups dock next to the inspector, and its History dock next to the files.
            Some(mut dock) if let Some(home) = panel.home().filter(|home| dock.contains(*home)) => {
                dock.insert(panel, home, Placement::Tab);
                Some(dock)
            }
            // Godot's Import dock is a tab next to its Scene dock.
            Some(mut dock) if panel == Panel::Import && dock.contains(Panel::Scene) => {
                dock.insert(panel, Panel::Scene, Placement::Tab);
                Some(dock)
            }
            Some(mut dock) if panel.bottom() => {
                match Panel::ALL
                    .into_iter()
                    .find(|other| *other != panel && other.bottom() && dock.contains(*other))
                {
                    Some(other) => {
                        dock.insert(panel, other, Placement::Tab);
                        Some(dock)
                    }
                    // Godot opens them under its main area, between the side docks.
                    None if self.interface() == ProfileId::Godot && dock.has_center() => {
                        dock.place_under_center(panel);
                        Some(dock)
                    }
                    None => Some(Dock::split(Axis::Vertical, 0.6, dock, Dock::panel(panel))),
                }
            }
            Some(dock) => Some(Dock::split(
                Axis::Horizontal,
                0.66,
                dock,
                Dock::panel(panel),
            )),
            None => Some(Dock::panel(panel)),
        };
    }

    /// Where a panel opens in Zones, Duo, Documents, Linear and Objet. The code never
    /// takes the place of the view, except in Documents and Linear, where both are tabs.
    fn place(&self, mut dock: Dock, panel: Panel) -> Dock {
        let documents = self.interface().documents();
        let beside = |dock: &Dock, panels: &[Panel]| panels.iter().copied().find(|other| *other != panel && dock.contains(*other));
        let (target, placement) = match panel {
            Panel::Scene => (beside(&dock, &[Panel::Files]), Placement::Before(Axis::Vertical)),
            Panel::Files => (beside(&dock, &[Panel::Scene]), Placement::After(Axis::Vertical)),
            Panel::Import => (beside(&dock, &[Panel::Files, Panel::Scene, Panel::Inspector]), Placement::Tab),
            Panel::Groups => (beside(&dock, &[Panel::Inspector, Panel::Scene]), Placement::Tab),
            Panel::History => (beside(&dock, &[Panel::Files, Panel::Scene, Panel::Inspector]), Placement::Tab),
            Panel::Script | Panel::Project | Panel::Export if documents => (beside(&dock, &[Panel::Viewport, Panel::Script]), Placement::Tab),
            Panel::Project | Panel::Export => match beside(&dock, &[Panel::Script]) {
                Some(code) => (Some(code), Placement::Tab),
                None => (beside(&dock, &[Panel::Viewport]), Placement::After(Axis::Horizontal)),
            },
            Panel::Script | Panel::Animation if self.interface() == ProfileId::Object && dock.contains(Panel::Inspector) => (Some(Panel::Inspector), Placement::Tab),
            Panel::Script => (beside(&dock, &[Panel::Viewport]), Placement::After(Axis::Horizontal)),
            Panel::Viewport => (beside(&dock, &[Panel::Script]), if documents { Placement::Tab } else { Placement::Before(Axis::Horizontal) }),
            _ => (Panel::ALL.into_iter().find(|other| *other != panel && other.bottom() && panel.bottom() && dock.contains(*other)), Placement::Tab),
        };
        if let Some(target) = target {
            dock.insert(panel, target, placement);
            return dock;
        }
        match panel {
            Panel::Scene | Panel::Files | Panel::Import => Dock::split(Axis::Horizontal, 0.22, Dock::panel(panel), dock),
            _ if panel.bottom() => Dock::split(Axis::Vertical, 0.68, dock, Dock::panel(panel)),
            Panel::Inspector | Panel::Groups | Panel::History => Dock::split(Axis::Horizontal, 0.76, dock, Dock::panel(panel)),
            _ => Dock::split(Axis::Horizontal, 0.5, dock, Dock::panel(panel)),
        }
    }

    /// Shows another editor in the area of this one.
    pub fn replace(&mut self, panel: Panel, next: Panel) {
        if let Some(dock) = &mut self.dock {
            dock.replace(panel, next);
        }
    }

    /// Splits the area of a panel. The new one gets an editor that is not shown
    /// yet, since each is shown once. None when they all are.
    pub fn split_area(&mut self, panel: Panel, axis: Axis) -> Option<Panel> {
        use Panel::*;
        let dock = self.dock.as_mut()?;
        let next = [Script, Viewport, Scene, Inspector, Files, Output, Animation, Debugger, Search]
            .into_iter()
            .chain(Panel::ALL)
            .find(|next| !dock.contains(*next))?;
        dock.insert(next, panel, Placement::After(axis));
        Some(next)
    }

    /// Shows or hides the panels of `wanted` that the other workspace showed or hid.
    pub fn keep_sides(&mut self, wanted: &[(Panel, bool)]) {
        for &(panel, shown) in wanted {
            if self.dock.as_ref().is_some_and(|dock| dock.contains(panel) != shown) {
                self.toggle(panel);
            }
        }
    }

    /// Brings back a workspace as it came.
    pub fn reset(&mut self) -> io::Result<()> {
        let name = self.prefs.active.clone();
        self.prefs.spaces.remove(&space_key(self.prefs.interface, &name));
        self.select(&name)
    }

    /// Closes the bottom panels, as a click on the open one's name does in Godot.
    pub fn close_bottom(&mut self) {
        for panel in Panel::ALL.into_iter().filter(|panel| panel.bottom()) {
            self.dock = self.dock.take().and_then(|dock| dock.remove(panel));
        }
    }

    pub fn move_panel(&mut self, panel: Panel, target: Panel, placement: Placement) {
        if panel == target || !self.dock.as_ref().is_some_and(|dock| dock.contains(target)) {
            return;
        }
        if let Some(mut dock) = self.dock.take().and_then(|dock| dock.remove(panel)) {
            dock.insert(panel, target, placement);
            self.dock = Some(dock);
        }
    }

    /// Places a panel along a whole edge of the window, around every other panel.
    /// `first` puts it on the left or at the top.
    pub fn move_to_edge(&mut self, panel: Panel, axis: Axis, first: bool) {
        let Some(rest) = self.dock.take().and_then(|dock| dock.remove(panel)) else {
            self.dock = Some(Dock::panel(panel));
            return;
        };
        let side = edge_share(axis);
        self.dock = Some(if first {
            Dock::split(axis, side, Dock::panel(panel), rest)
        } else {
            Dock::split(axis, 1. - side, rest, Dock::panel(panel))
        });
    }

    pub fn activate(&mut self, panel: Panel) {
        if let Some(dock) = &mut self.dock {
            dock.activate(panel);
        }
    }

    pub fn resize(&mut self, branch: &[bool], distance: f32, room: f32, kept: f32) {
        if let Some(dock) = &mut self.dock {
            let main = dock.main();
            dock.resize(branch, distance, room, kept, main);
        }
    }

    /// Gives this share to the first half, for the tests.
    pub fn set_share(&mut self, branch: &[bool], share: f32) {
        self.resize(branch, share * 1000., 1000., share);
    }

    pub fn open_half(&mut self, branch: &[bool]) {
        if let Some(dock) = &mut self.dock {
            let main = dock.main();
            dock.open_half(branch, main);
        }
    }

    /// Whether a side of the main area is open. None when it has no panel to show.
    pub fn side_open(&self, side: Side) -> Option<bool> {
        let mut dock = self.dock.clone()?;
        if let Some(main) = dock.main()
            && let Some((split, half)) = dock.side(side, main)
        {
            return Some(split.closed() != Some(half));
        }
        side.panels().iter().any(|panel| !dock.contains(*panel)).then_some(false)
    }

    pub fn folded(&self, panel: Panel) -> bool {
        self.dock.as_ref().is_some_and(|dock| dock.folded(panel))
    }

    /// Closes a side of the main area, or opens it with the panels it had. A
    /// side with none gets the tree and the files, or the properties.
    pub fn toggle_side(&mut self, side: Side) {
        let Some(dock) = &mut self.dock else { return };
        if let Some(main) = dock.main()
            && let Some((split, half)) = dock.side(side, main)
        {
            split.share_out(Some(main), |_, closed| *closed = if *closed == Some(half) { None } else { Some(half) });
            return;
        }
        let missing = |panels: &[Panel]| panels.iter().copied().filter(|panel| !dock.contains(*panel)).collect::<Vec<_>>();
        let added = match missing(side.panels())[..] {
            [first, second] => Dock::split(Axis::Vertical, 0.55, Dock::panel(first), Dock::panel(second)),
            [only] => Dock::panel(only),
            _ => return,
        };
        let rest = std::mem::replace(dock, Dock::panel(Panel::Viewport));
        *dock = if side == Side::Left { Dock::split(Axis::Horizontal, 0.22, added, rest) } else { Dock::split(Axis::Horizontal, 0.76, rest, added) };
    }

    fn valid_name(name: &str) -> bool {
        !name.is_empty()
            && name == name.trim()
            && name.chars().count() <= 40
            && !name.chars().any(char::is_control)
            && !provided(name)
    }

    pub fn save_as(&mut self, name: &str, width: f32) -> Result<(), String> {
        let name = name.trim();
        if !Self::valid_name(name) {
            return Err(
                "Choisissez un nom de 1 à 40 caractères, différent des dispositions fournies."
                    .into(),
            );
        }
        if self.prefs.custom.contains_key(name) {
            return Err("Ce nom est déjà utilisé.".into());
        }
        let displayed = self.display_dock(width);
        let previous_dock = std::mem::replace(&mut self.dock, displayed);
        let previous = std::mem::replace(&mut self.prefs.active, name.into());
        if let Err(error) = self.commit() {
            self.prefs.custom.remove(name);
            self.prefs.active = previous;
            self.dock = previous_dock;
            return Err(error.to_string());
        }
        Ok(())
    }

    pub fn delete_active(&mut self) -> io::Result<()> {
        if self.prefs.custom.remove(&self.prefs.active).is_some() {
            let first = if self.interface().modern() { self.interface().parts().1 } else { STOCK };
            self.select(first)?;
        }
        Ok(())
    }

    pub fn commit(&mut self) -> io::Result<()> {
        if provided(self.active()) {
            let key = space_key(self.prefs.interface, &self.prefs.active);
            // As it came: it still follows the size of the window.
            if self.dock.as_ref() == Some(&Dock::preset(&self.prefs.active)) {
                self.prefs.spaces.remove(&key);
            } else {
                self.prefs.spaces.insert(key, self.dock.clone());
            }
            self.persist()?;
        } else if !provided(self.active()) {
            self.prefs
                .custom
                .insert(self.prefs.active.clone(), self.dock.clone());
            self.persist()?;
        }
        Ok(())
    }

    pub fn large_files(&self) -> bool {
        self.prefs.large_files
    }

    pub fn set_large_files(&mut self, large: bool) -> io::Result<()> {
        self.prefs.large_files = large;
        self.persist()
    }

    pub fn snapping(&self) -> Snapping {
        self.prefs.snapping
    }

    pub fn set_snapping(&mut self, snapping: Snapping) -> io::Result<()> {
        self.prefs.snapping = snapping;
        self.persist()
    }

    pub fn favorite_nodes(&self) -> &[String] {
        &self.prefs.favorite_nodes
    }

    pub fn recent_nodes(&self) -> &[String] {
        &self.prefs.recent_nodes
    }

    pub fn turn_favorite_node(&mut self, name: &str) -> io::Result<()> {
        let nodes = &mut self.prefs.favorite_nodes;
        match nodes.iter().position(|node| node == name) {
            Some(at) => _ = nodes.remove(at),
            None => nodes.push(name.to_owned()),
        }
        self.persist()
    }

    /// The class goes first among the last `most` ones created.
    pub fn used_node(&mut self, name: &str, most: usize) -> io::Result<()> {
        let nodes = &mut self.prefs.recent_nodes;
        nodes.retain(|node| node != name);
        nodes.insert(0, name.to_owned());
        nodes.truncate(most);
        self.persist()
    }

    pub fn file_sort(&self) -> Sort {
        self.prefs.file_sort
    }

    pub fn set_file_sort(&mut self, sort: Sort) -> io::Result<()> {
        self.prefs.file_sort = sort;
        self.persist()
    }

    pub fn canvas_snapping(&self) -> CanvasSnapping {
        self.prefs.canvas_snapping
    }

    pub fn set_canvas_snapping(&mut self, snapping: CanvasSnapping) -> io::Result<()> {
        self.prefs.canvas_snapping = snapping;
        self.persist()
    }

    pub fn daylight(&self) -> Daylight {
        self.prefs.daylight
    }

    pub fn set_daylight(&mut self, light: Daylight) -> io::Result<()> {
        self.prefs.daylight = light;
        self.persist()
    }

    /// Whether the 3D views show the origin, then the grid.
    pub fn guides(&self) -> (bool, bool) {
        (self.prefs.origin, self.prefs.grid)
    }

    pub fn set_guides(&mut self, origin: bool, grid: bool) -> io::Result<()> {
        (self.prefs.origin, self.prefs.grid) = (origin, grid);
        self.persist()
    }

    pub fn interface(&self) -> ProfileId {
        self.prefs.interface.unwrap_or(ProfileId::Workbench)
    }

    pub fn set_interface(&mut self, interface: ProfileId) -> io::Result<()> {
        self.prefs.interface = Some(interface);
        self.persist()
    }

    pub fn colors(&self) -> ColorsId {
        self.prefs.theme
    }

    pub fn set_colors(&mut self, colors: ColorsId) -> io::Result<()> {
        self.prefs.theme = colors;
        self.persist()
    }

    pub fn own(&self) -> Own {
        self.prefs.own
    }

    pub fn set_own(&mut self, own: Own, keep: bool) -> io::Result<()> {
        self.prefs.own = own;
        if keep { self.persist() } else { Ok(()) }
    }

    pub fn room(&self) -> (TextSize, Density) {
        (self.prefs.text_size, self.prefs.density)
    }

    pub fn set_room(&mut self, size: TextSize, density: Density) -> io::Result<()> {
        (self.prefs.text_size, self.prefs.density) = (size, density);
        self.persist()
    }

    pub fn style(&self) -> StyleId {
        self.prefs.style.unwrap_or_default()
    }

    pub fn set_style(&mut self, style: StyleId) -> io::Result<()> {
        self.prefs.style = Some(style);
        self.persist()
    }

    pub fn mode(&self) -> Mode {
        self.prefs.mode
    }

    pub fn set_mode(&mut self, mode: Mode) -> io::Result<()> {
        self.prefs.mode = mode;
        self.persist()
    }

    /// What is chosen now, as a preset holds it.
    pub fn look(&self) -> Look {
        Look { interface: self.interface(), layout: self.active().to_owned(), style: self.style(), colors: self.colors(), own: (self.colors() == ColorsId::Own).then(|| self.own()), keymap: self.keymap() }
    }

    pub fn presets(&self) -> impl Iterator<Item = (&str, &Look)> {
        self.prefs.presets.iter().map(|(name, look)| (name.as_str(), look))
    }

    /// The panels of a look, as they come, for its drawing.
    pub fn sketch(&self, look: &Look) -> Option<Dock> {
        self.prefs.custom.get(&look.layout).cloned().unwrap_or_else(|| Some(Dock::preset(&look.layout)))
    }

    pub fn preset(&self, name: &str) -> Option<&Look> {
        self.prefs.presets.get(name)
    }

    /// Keeps what is chosen now under a name, which replaces an older one.
    pub fn save_preset(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if !Self::valid_name(name) || ProfileId::ALL.iter().any(|id| id.label().eq_ignore_ascii_case(name)) {
            return Err("Choisissez un autre nom pour ce préréglage.".into());
        }
        let look = self.look();
        self.prefs.presets.insert(name.to_owned(), look);
        self.persist().map_err(|error| format!("Impossible d’enregistrer le préréglage. {error}"))
    }

    pub fn delete_preset(&mut self, name: &str) -> io::Result<()> {
        self.prefs.presets.remove(name);
        self.persist()
    }

    /// Whether the interface in use has this layout.
    pub fn has(&self, name: &str) -> bool {
        self.prefs.custom.contains_key(name) || self.spaces().iter().any(|space| space.name == name)
    }

    pub fn keymap(&self) -> KeymapId {
        self.prefs.keymap
    }

    pub fn set_keymap(&mut self, keymap: KeymapId) -> io::Result<()> {
        self.prefs.keymap = keymap;
        self.persist()
    }

    fn persist(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut staged, &self.prefs)?;
        writeln!(staged)?;
        staged.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Panel::*;

    #[test]
    fn a_side_dragged_away_closes_and_comes_back_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        let mut layout = Layout::open(Some(path.clone()));
        // The tree and the files, 265 points of 1000, then dragged to the edge.
        let kept = layout.dock.as_ref().unwrap().fraction(&[]).unwrap();
        layout.resize(&[], 90., 1000., kept);
        assert_eq!(layout.dock.as_ref().unwrap().fraction(&[]), Some(0.09), "no smallest width but the one that closes");
        layout.resize(&[], 40., 1000., kept);
        assert_eq!([Side::Left, Side::Right].map(|side| layout.side_open(side)), [Some(false), Some(true)]);
        let dock = layout.dock.as_ref().unwrap();
        assert!(dock.contains(Scene) && !dock.shows(Scene) && dock.shows(Viewport));
        layout.commit().unwrap();
        let mut layout = Layout::open(Some(path));
        let inspector = |layout: &Layout, share: f32| (1. - layout.dock.as_ref().unwrap().fraction(&[true]).unwrap()) * share;
        let width = inspector(&layout, 1.);
        assert_eq!(layout.side_open(Side::Left), Some(false), "kept between launches");
        layout.toggle_side(Side::Left);
        assert!(layout.dock.as_ref().unwrap().shows(Files));
        assert_eq!(layout.dock.as_ref().unwrap().fraction(&[]), Some(kept));
        assert!((inspector(&layout, 1. - kept) - width).abs() < 0.001, "the other side keeps its width");
        // The view never closes, whatever is dragged.
        layout.resize(&[true], 10., 700., 0.6);
        assert!(layout.dock.as_ref().unwrap().shows(Viewport));
        // Asking for a panel of a closed side opens it.
        layout.toggle_side(Side::Right);
        layout.toggle(Inspector);
        assert_eq!(layout.side_open(Side::Right), Some(true));
        // The view alone gets the usual panels.
        layout.select(FOCUS).unwrap();
        layout.toggle_side(Side::Left);
        layout.toggle_side(Side::Right);
        assert!([Scene, Files, Viewport, Inspector].iter().all(|panel| layout.dock.as_ref().unwrap().shows(*panel)));
        layout.reset().unwrap();
        assert_eq!(layout.dock, Some(Dock::panel(Viewport)));
    }

    #[test]
    fn a_preset_keeps_each_part_but_not_the_mode() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        // Written before the styles: the window keeps the shapes it had.
        std::fs::write(&path, r#"{"version":1,"active":"Zones · Code","custom":{},"theme":"workbench","keymap":"godot","interface":"zones"}"#).unwrap();
        let mut layout = Layout::open(Some(path.clone()));
        assert_eq!((layout.interface(), layout.style(), layout.colors(), layout.mode()), (ProfileId::Zones, StyleId::Workbench, ColorsId::Workbench, Mode::Dark));
        layout.set_style(StyleId::Linear).unwrap();
        layout.set_colors(ColorsId::Linear).unwrap();
        for taken in ["", "  ", "Zones", "godot"] {
            assert!(layout.save_preset(taken).is_err(), "{taken}");
        }
        layout.save_preset(" Le mien ").unwrap();
        layout.set_mode(Mode::Light).unwrap();
        layout.set_style(StyleId::Godot).unwrap();
        let mut again = Layout::open(Some(path));
        assert_eq!((again.style(), again.mode()), (StyleId::Godot, Mode::Light));
        let kept = again.preset("Le mien").unwrap().clone();
        assert_eq!((kept.interface, kept.style, kept.colors), (ProfileId::Zones, StyleId::Linear, ColorsId::Linear));
        assert!(!ProfileId::ALL.iter().any(|id| kept.is(*id)));
        again.delete_preset("Le mien").unwrap();
        assert!(again.preset("Le mien").is_none());
    }

    #[test]
    fn keeps_presets_and_persists_named_docks_and_current_layout() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        let mut layout = Layout::open(Some(path.clone()));
        let stock = layout.dock.clone();
        assert_eq!(layout.active(), STOCK);
        layout.select(FOCUS).unwrap();
        assert!(!layout.dock.as_ref().unwrap().contains(Scene));
        layout.move_panel(Scene, Viewport, Placement::After(Axis::Vertical));
        layout.move_panel(Inspector, Scene, Placement::Tab);
        layout.activate(Scene);
        layout.resize(&[], 620., 1000., 0.5);
        layout.save_as("Mon niveau", 1240.).unwrap();
        layout.toggle(Viewport);
        layout.commit().unwrap();
        let saved = layout.dock.clone();
        layout.set_colors(ColorsId::Godot).unwrap();
        assert_eq!(Layout::open(Some(path.clone())).colors(), ColorsId::Godot);
        layout.set_keymap(KeymapId::Workbench).unwrap();
        assert_eq!(Layout::open(Some(path.clone())).keymap(), KeymapId::Workbench);
        layout.set_keymap(KeymapId::Godot).unwrap();
        layout.set_colors(ColorsId::Workbench).unwrap();
        let mut reopened = Layout::open(Some(path));
        assert_eq!(reopened.active(), "Mon niveau");
        assert_eq!(reopened.dock, saved);
        assert!(saved.as_ref().unwrap().shows(Scene));
        assert!(!saved.as_ref().unwrap().shows(Inspector));
        reopened.select(STOCK).unwrap();
        assert_eq!(reopened.dock, stock);
        reopened.select(FOCUS).unwrap();
        assert_eq!(reopened.dock, Some(Dock::panel(Viewport)));
        reopened.select("Mon niveau").unwrap();
        assert_eq!(reopened.dock, saved);
    }

    #[test]
    fn can_restore_from_empty_and_recover_from_invalid_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        let mut layout = Layout::open(Some(path.clone()));
        layout.set_interface(ProfileId::Workbench).unwrap();
        assert!(!layout.dock.as_ref().unwrap().contains(Output));
        layout.toggle(Output);
        assert!(matches!(
            layout.dock.as_ref(),
            Some(Dock::Split { axis: Axis::Vertical, second, .. }) if second.shows(Output)
        ));
        layout.toggle(Animation);
        assert!(matches!(
            layout.dock.as_ref(),
            Some(Dock::Split { axis: Axis::Vertical, second, .. })
                if matches!(second.as_ref(), Dock::Tabs { panels, active: Animation } if panels == &[Output, Animation])
        ));
        layout.toggle(Animation);
        // Every shown panel: Script, Projet, Import, Débogueur, Export, Recherche, TileSet, SpriteFrames, Comparaison, Nœuds du projet, Éditeur de shader, Audio, Groupes and Historique are not part of the preset.
        for panel in Panel::ALL.into_iter().filter(|panel| !matches!(panel, Animation | Script | Project | Import | Debugger | Export | Search | TileSet | SpriteFrames | Compare | Nodes | Shader | Audio | Groups | History)) {
            layout.toggle(panel);
        }
        assert_eq!(layout.dock, None);
        layout.save_as("Vide", 1240.).unwrap();
        assert_eq!(Layout::open(Some(path.clone())).dock, None);
        layout.toggle(Viewport);
        assert!(layout.dock.as_ref().unwrap().shows(Viewport));
        assert!(layout.save_as("Vide", 1240.).is_err());
        assert!(layout.save_as(STOCK, 1240.).is_err());
        std::fs::write(&path, "broken").unwrap();
        assert_eq!(Layout::open(Some(path)).active(), STOCK);
    }

    #[test]
    fn the_godot_interface_keeps_its_bottom_panels_under_the_main_area() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        // The preferences written before the interfaces: the stock layout becomes Godot's.
        std::fs::write(&path, r#"{"version":1,"active":"Godot 4.8","custom":{},"theme":"workbench","keymap":"godot"}"#).unwrap();
        let mut layout = Layout::open(Some(path.clone()));
        assert_eq!((layout.interface(), layout.colors()), (ProfileId::Godot, ColorsId::Godot));
        // A chosen interface and theme stay.
        layout.set_interface(ProfileId::Workbench).unwrap();
        layout.set_colors(ColorsId::Workbench).unwrap();
        assert_eq!((Layout::open(Some(path.clone())).interface(), Layout::open(Some(path)).colors()), (ProfileId::Workbench, ColorsId::Workbench));
        layout.set_interface(ProfileId::Godot).unwrap();
        // Side docks of 280 points, as in Godot.
        let Some(Dock::Split { fraction, .. }) = layout.display_dock(1232.) else { panic!("no docks") };
        assert!((fraction * 1229. - 280.).abs() < 0.5, "{fraction}");
        layout.keep_display_sizes(1232.);
        layout.toggle(Output);
        layout.toggle(Animation);
        layout.toggle(Script);
        let Some(Dock::Split { second, .. }) = &layout.dock else { panic!("no docks") };
        let Dock::Split { first: center, second: inspector, .. } = second.as_ref() else { panic!("no center") };
        assert!(center.is_center() && !inspector.has_center() && !second.is_center());
        let Dock::Split { axis: Axis::Vertical, first: main, second: bottom, .. } = center.as_ref() else { panic!("no bottom") };
        assert!(main.shows(Script) && main.contains(Viewport));
        assert!(matches!(bottom.as_ref(), Dock::Tabs { panels, .. } if panels == &[Output, Animation]));
        layout.close_bottom();
        assert!(!layout.dock.as_ref().unwrap().contains(Output) && layout.dock.as_ref().unwrap().shows(Script));
    }

    #[test]
    fn moves_a_nested_panel_back_along_the_bottom_edge() {
        let mut layout = Layout::open(None);
        layout.toggle(Animation);
        layout.move_panel(Animation, Viewport, Placement::After(Axis::Horizontal));
        assert!(!matches!(
            layout.dock.as_ref(),
            Some(Dock::Split { axis: Axis::Vertical, .. })
        ));
        layout.move_to_edge(Animation, Axis::Vertical, false);
        assert!(matches!(
            layout.dock.as_ref(),
            Some(Dock::Split { axis: Axis::Vertical, first, second, .. })
                if first.as_ref() == &Dock::preset(STOCK)
                    && second.as_ref() == &Dock::panel(Animation)
        ));
        layout.move_to_edge(Scene, Axis::Horizontal, true);
        assert!(matches!(
            layout.dock.as_ref(),
            Some(Dock::Split { axis: Axis::Horizontal, first, .. })
                if first.as_ref() == &Dock::panel(Scene)
        ));
        assert!(layout.dock.as_ref().unwrap().valid(&mut HashSet::new()));
    }
}
