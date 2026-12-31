//! Every editor action as one list: its name, its menu and its shortcuts.
//! Menus, key bindings and the command search all read this list, so they
//! cannot disagree. Escape stays in the key handler, because what it cancels
//! depends on what is in progress.

use crate::file_actions::{FileName, NewFile};
use crate::layout::{FOCUS, Panel, STOCK};
use crate::theme::{self, ColorsId, Mode, StyleId};
use crate::transform::Component;
use crate::views::ViewAxis;
use gpui::{App, Context, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem, Window};
use serde::{Deserialize, Serialize};

use super::Workbench;

/// The key context of the window. `typing` is added while a text field takes
/// the keys, so that shortcuts like Delete or F reach the field instead.
pub const CONTEXT: &str = "Workbench";
const BINDING_CONTEXT: &str = "Workbench && !typing";

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Command {
    Save,
    SaveAs,
    SaveAll,
    /// The next workspace of the interface.
    NextSpace,
    /// The chosen file in the code editor, even a scene.
    OpenAsText,
    /// Any file of the project by its name, or only a scene or a script.
    QuickOpen,
    QuickOpenScene,
    QuickOpenScript,
    OpenProject,
    NewProject,
    Quit,
    Undo,
    Redo,
    Duplicate,
    CutNodes,
    CopyNodes,
    PasteNodes,
    PasteBeside,
    /// Before or after the next sibling.
    MoveNodeUp,
    MoveNodeDown,
    Delete,
    Rename,
    /// Several names at once.
    BatchRename,
    ChangeType,
    MakeRoot,
    SaveBranch,
    UniqueName,
    /// The file of an instance, in Fichiers.
    ShowInFiles,
    AddNode,
    /// Any class of node, in Godot's dialog.
    CreateNode,
    /// A ready node, such as a cube or a light, put where one clicks in the view.
    PlaceNode,
    Frame,
    Views(u8),
    /// Turns the active view to a side of the world, or changes its projection.
    View(ViewAxis),
    /// Looks at the origin of the world.
    FrameOrigin,
    /// Ends the preview's Godot and starts it again.
    RestartPreview,
    TogglePanel(Panel),
    ResetLayout,
    Colors(ColorsId),
    Search,
    /// The gizmo of the 3D view: move, rotate or scale.
    Tool(Component),
    /// Blender's G, R and S: transform the selection by the pointer.
    Modal(Component),
    Keymap(KeymapId),
    /// A preset: a layout with its style, its colors and its shortcuts.
    Profile(ProfileId),
    /// Only where the panels are.
    Arrange(ProfileId),
    Style(StyleId),
    Mode(Mode),
    TextSize(theme::TextSize),
    Density(theme::Density),
    /// Opens the selected node's script in the Script panel.
    OpenScript,
    AttachScript,
    SaveScript,
    FormatScript,
    FindInScript,
    ReplaceInScript,
    FindInFiles,
    CloseScript,
    NextScript,
    PreviousScript,
    ReplaceInFiles,
    GotoLine,
    GotoFunction,
    GotoDefinition,
    GoBack,
    RunProject,
    RunScene,
    RunTests,
    /// Shows the Export panel.
    ExportProject,
    StopRun,
    /// The game stopped by the debugger goes on, or by one step.
    DebugContinue,
    DebugPause,
    DebugStepOver,
    DebugStepInto,
    DebugStepOut,
    /// Closes the shown scene, as ⌘W does outside the scripts.
    CloseScene,
    ReopenScene,
    OpenScene,
    NextScene,
    PreviousScene,
    /// The main areas of Godot: 2D or 3D, scripts, and the running game.
    ShowView,
    ShowScript,
    ShowGame,
    /// The settings of the project, in their panel.
    ProjectSettings,
    /// The layouts, and which panels are shown.
    Layouts,
    /// Hides the docks around the main area.
    DistractionFree,
    /// Shows or hides the last bottom panel.
    BottomPanel,
    LeftPanels,
    RightPanels,
    FullScreen,
    /// Shows or hides the selected node in the game.
    ToggleVisibility,
    /// A click in the view leaves locked nodes alone.
    LockNodes,
    UnlockNodes,
    /// A click on a child takes its parent.
    GroupNodes,
    UngroupNodes,
    CopyNodePath,
    FilterNodes,
    LocalSpace,
    /// Whether the gestures of the 3D view snap to a step, and the steps.
    Snap,
    /// The 2D view: the sides of the other nodes, then the grid.
    SmartSnap,
    GridSnap,
    SnapSettings,
    /// The 3D view: down to the first solid thing.
    SnapToFloor,
    /// The axes of the origin in the 3D views.
    ShowOrigin,
    /// The grid of the ground in the 3D views.
    ShowGrid,
    PreviewSun,
    PreviewEnvironment,
    DaylightSettings,
    PlayAnimation,
    StopAnimation,
    ToggleBreakpoint,
    NewFolder,
    /// An empty scene in a new tab, as Godot's ⌘N.
    NewScene,
    NewSceneFile,
    NewScriptFile,
    NewShaderFile,
    /// The file chosen in Fichiers.
    RenameFile,
    /// How Godot imports the file chosen in Fichiers.
    ImportSettings,
    /// The files chosen, among the favorites of Fichiers.
    AddFavorite,
    RemoveFavorite,
    DeleteFile,
}

/// A set of shortcuts for the same commands.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeymapId {
    /// The shortcuts of the Godot editor on macOS.
    #[default]
    Godot,
    /// Shortcuts inspired by Blender: ⇧A, ⇧D, X, F3.
    Workbench,
}

impl KeymapId {
    #[cfg(test)]
    pub const ALL: [Self; 2] = [Self::Godot, Self::Workbench];

    pub fn label(self) -> &'static str {
        match self {
            Self::Godot => "Raccourcis Godot",
            Self::Workbench => "Raccourcis Workbench (Blender)",
        }
    }
}

/// An interface: the shape of the window, with a theme, a layout and a keymap
/// chosen together. The last three can still be changed on their own afterwards.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileId {
    Godot,
    Workbench,
    /// Areas that can each become any editor, as in Blender.
    Zones,
    /// The view and the code side by side.
    Duo,
    /// Scenes and files are all tabs.
    Documents,
    /// The tree and the files on the window itself, then one card of tabs.
    Linear,
    /// What the selected node has: properties, code, signals, animations.
    Object,
}

impl ProfileId {
    pub const ALL: [Self; 7] = [Self::Godot, Self::Workbench, Self::Linear, Self::Zones, Self::Duo, Self::Documents, Self::Object];

    /// The name used by `WORKBENCH_INTERFACE`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| format!("{id:?}").eq_ignore_ascii_case(name))
    }

    /// The interfaces that share the single code editor, with its path and its sticky lines.
    pub fn modern(self) -> bool {
        !matches!(self, Self::Godot | Self::Workbench)
    }

    /// Whether the scenes and the files are tabs of one row, over the view.
    pub fn documents(self) -> bool {
        matches!(self, Self::Documents | Self::Linear)
    }

    /// Whether Fichiers shows its folders as a tree.
    pub fn tree(self) -> bool {
        self != Self::Workbench
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Godot => "Godot",
            Self::Workbench => "Workbench",
            Self::Zones => "Zones",
            Self::Duo => "Duo",
            Self::Documents => "Documents",
            Self::Linear => "Linear",
            Self::Object => "Autour de l’objet",
        }
    }

    /// The style that comes with a preset.
    pub fn style(self) -> StyleId {
        match self {
            Self::Godot => StyleId::Godot,
            Self::Zones => StyleId::Blender,
            Self::Linear => StyleId::Linear,
            Self::Workbench | Self::Documents | Self::Duo | Self::Object => StyleId::Workbench,
        }
    }

    pub fn parts(self) -> (ColorsId, &'static str, KeymapId) {
        match self {
            Self::Godot => (ColorsId::Godot, STOCK, KeymapId::Godot),
            Self::Workbench => (ColorsId::Workbench, FOCUS, KeymapId::Workbench),
            // Zones opens with the view on the left and the code on the right.
            Self::Zones => (ColorsId::Blender, "Zones · Code", KeymapId::Workbench),
            Self::Duo => (ColorsId::Workbench, "Duo · Duo", KeymapId::Workbench),
            Self::Documents => (ColorsId::Workbench, "Documents", KeymapId::Workbench),
            Self::Linear => (ColorsId::Linear, "Linear", KeymapId::Workbench),
            Self::Object => (ColorsId::Workbench, "Autour de l’objet", KeymapId::Workbench),
        }
    }
}

/// What a preset puts together. Dark or light is not part of it: that is the
/// user's room, not the preset's.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Look {
    pub interface: ProfileId,
    /// One of the workspaces of the layout, or one the user saved.
    pub layout: String,
    pub style: StyleId,
    pub colors: ColorsId,
    /// The colors the user made, when these are the ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<crate::own_colors::Own>,
    pub keymap: KeymapId,
}

impl Look {
    pub fn of(id: ProfileId) -> Self {
        let (colors, layout, keymap) = id.parts();
        Self { interface: id, layout: layout.into(), style: id.style(), colors, own: None, keymap }
    }

    pub fn palette(&self, dark: bool) -> &'static theme::Palette {
        self.own.map_or_else(|| self.colors.palette(dark), |own| own.palette(dark))
    }

    /// Whether it is this preset, in any of its workspaces.
    pub fn is(&self, id: ProfileId) -> bool {
        *self == Self { layout: self.layout.clone(), ..Self::of(id) }
    }
}

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(namespace = workbench, no_json)]
pub struct RunCommand(pub Command);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuName {
    App,
    Scene,
    Files,
    Edit,
    View,
    Game,
    Window,
    /// Presets, and each of their parts.
    Look,
    /// Godot's own menus.
    Project,
    Debug,
    Editor,
    /// What GDSuite Workbench adds to Godot.
    Workbench,
}

impl MenuName {
    /// The menus of an interface. Godot's come first, by their names, then the
    /// menu of the tools that Godot does not have.
    pub fn bar(godot: bool) -> &'static [Self] {
        if godot {
            &[Self::App, Self::Scene, Self::Project, Self::Debug, Self::Editor, Self::Workbench]
        } else {
            &[Self::App, Self::Scene, Self::Files, Self::Edit, Self::View, Self::Game, Self::Window, Self::Workbench]
        }
    }

    /// Godot has no menu for these actions: they are in its docks. Here they
    /// are in the docks too, and in these submenus with their shortcuts.
    fn inside(self, godot: bool) -> &'static [Self] {
        match self {
            Self::Workbench if godot => &[Self::Edit, Self::View, Self::Files],
            Self::Editor if godot => &[Self::Look],
            Self::Window if !godot => &[Self::Look],
            _ => &[],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::App => "GDSuite Workbench",
            Self::Scene => "Scène",
            Self::Files => "Fichiers",
            Self::Edit => "Édition",
            Self::View => "Vue",
            Self::Window => "Fenêtre",
            Self::Look => "Apparence",
            Self::Game => "Jeu",
            Self::Project => "Projet",
            Self::Debug => "Déboguer",
            Self::Editor => "Éditeur",
            Self::Workbench => "Workbench",
        }
    }
}

impl Command {
    /// Menu order. A `None` marks a separator.
    pub const MENU: &[Option<Self>] = &[
        Some(Self::Quit),
        Some(Self::ProjectSettings),
        None,
        Some(Self::RunProject),
        Some(Self::RunScene),
        None,
        Some(Self::ExportProject),
        None,
        Some(Self::StopRun),
        None,
        Some(Self::DebugPause),
        Some(Self::DebugContinue),
        Some(Self::DebugStepOver),
        Some(Self::DebugStepInto),
        Some(Self::DebugStepOut),
        None,
        Some(Self::ToggleBreakpoint),
        None,
        Some(Self::NewScene),
        Some(Self::OpenScene),
        Some(Self::ReopenScene),
        Some(Self::QuickOpen),
        Some(Self::QuickOpenScene),
        Some(Self::QuickOpenScript),
        None,
        Some(Self::OpenProject),
        Some(Self::NewProject),
        None,
        Some(Self::NewFolder),
        Some(Self::NewSceneFile),
        Some(Self::NewScriptFile),
        Some(Self::NewShaderFile),
        None,
        Some(Self::OpenAsText),
        Some(Self::ImportSettings),
        None,
        Some(Self::AddFavorite),
        Some(Self::RemoveFavorite),
        None,
        Some(Self::RenameFile),
        Some(Self::DeleteFile),
        None,
        Some(Self::Save),
        Some(Self::SaveAs),
        Some(Self::SaveAll),
        Some(Self::SaveScript),
        Some(Self::Undo),
        Some(Self::Redo),
        None,
        Some(Self::NextScene),
        Some(Self::PreviousScene),
        Some(Self::CloseScene),
        None,
        Some(Self::Search),
        None,
        Some(Self::Layouts),
        Some(Self::DistractionFree),
        Some(Self::LeftPanels),
        Some(Self::RightPanels),
        Some(Self::BottomPanel),
        Some(Self::FullScreen),
        None,
        Some(Self::ShowView),
        Some(Self::ShowScript),
        Some(Self::ShowGame),
        None,
        Some(Self::RunTests),
        None,
        Some(Self::AddNode),
        Some(Self::CreateNode),
        Some(Self::PlaceNode),
        Some(Self::Modal(Component::Position)),
        Some(Self::Modal(Component::Rotation)),
        Some(Self::Modal(Component::Scale)),
        Some(Self::CutNodes),
        Some(Self::CopyNodes),
        Some(Self::PasteNodes),
        Some(Self::PasteBeside),
        Some(Self::Duplicate),
        Some(Self::MoveNodeUp),
        Some(Self::MoveNodeDown),
        Some(Self::Rename),
        Some(Self::BatchRename),
        Some(Self::ChangeType),
        Some(Self::MakeRoot),
        Some(Self::SaveBranch),
        Some(Self::UniqueName),
        Some(Self::ShowInFiles),
        Some(Self::Delete),
        Some(Self::ToggleVisibility),
        Some(Self::LockNodes),
        Some(Self::UnlockNodes),
        Some(Self::GroupNodes),
        Some(Self::UngroupNodes),
        Some(Self::CopyNodePath),
        Some(Self::FilterNodes),
        Some(Self::PlayAnimation),
        Some(Self::StopAnimation),
        Some(Self::Frame),
        Some(Self::OpenScript),
        Some(Self::AttachScript),
        Some(Self::FormatScript),
        Some(Self::FindInScript),
        Some(Self::ReplaceInScript),
        Some(Self::FindInFiles),
        Some(Self::ReplaceInFiles),
        Some(Self::GotoLine),
        Some(Self::GotoFunction),
        Some(Self::GotoDefinition),
        Some(Self::GoBack),
        Some(Self::NextScript),
        Some(Self::PreviousScript),
        Some(Self::CloseScript),
        None,
        Some(Self::Tool(Component::Position)),
        Some(Self::Tool(Component::Rotation)),
        Some(Self::Tool(Component::Scale)),
        Some(Self::LocalSpace),
        Some(Self::Snap),
        Some(Self::SmartSnap),
        Some(Self::GridSnap),
        Some(Self::SnapSettings),
        Some(Self::SnapToFloor),
        None,
        Some(Self::Views(1)),
        Some(Self::Views(2)),
        Some(Self::Views(4)),
        None,
        Some(Self::ShowOrigin),
        Some(Self::ShowGrid),
        Some(Self::PreviewSun),
        Some(Self::PreviewEnvironment),
        Some(Self::DaylightSettings),
        None,
        Some(Self::RestartPreview),
        Some(Self::TogglePanel(Panel::Scene)),
        Some(Self::TogglePanel(Panel::Files)),
        Some(Self::TogglePanel(Panel::Viewport)),
        Some(Self::TogglePanel(Panel::Inspector)),
        Some(Self::TogglePanel(Panel::Output)),
        Some(Self::TogglePanel(Panel::Debugger)),
        Some(Self::TogglePanel(Panel::Animation)),
        Some(Self::TogglePanel(Panel::Script)),
        Some(Self::TogglePanel(Panel::Project)),
        Some(Self::TogglePanel(Panel::Import)),
        Some(Self::TogglePanel(Panel::Export)),
        Some(Self::TogglePanel(Panel::Search)),
        Some(Self::TogglePanel(Panel::TileSet)),
        Some(Self::TogglePanel(Panel::SpriteFrames)),
        Some(Self::TogglePanel(Panel::Compare)),
        Some(Self::TogglePanel(Panel::Nodes)),
        Some(Self::TogglePanel(Panel::Shader)),
        Some(Self::TogglePanel(Panel::Audio)),
        Some(Self::TogglePanel(Panel::Groups)),
        Some(Self::TogglePanel(Panel::History)),
        None,
        Some(Self::View(ViewAxis::Top)),
        Some(Self::View(ViewAxis::Bottom)),
        Some(Self::View(ViewAxis::Left)),
        Some(Self::View(ViewAxis::Right)),
        Some(Self::View(ViewAxis::Front)),
        Some(Self::View(ViewAxis::Rear)),
        Some(Self::View(ViewAxis::Perspective)),
        Some(Self::View(ViewAxis::Orthogonal)),
        Some(Self::FrameOrigin),
        None,
        Some(Self::NextSpace),
        Some(Self::ResetLayout),
        None,
        Some(Self::Profile(ProfileId::Godot)),
        Some(Self::Profile(ProfileId::Workbench)),
        Some(Self::Profile(ProfileId::Linear)),
        Some(Self::Profile(ProfileId::Zones)),
        Some(Self::Profile(ProfileId::Duo)),
        Some(Self::Profile(ProfileId::Documents)),
        Some(Self::Profile(ProfileId::Object)),
        None,
        Some(Self::Arrange(ProfileId::Godot)),
        Some(Self::Arrange(ProfileId::Workbench)),
        Some(Self::Arrange(ProfileId::Linear)),
        Some(Self::Arrange(ProfileId::Zones)),
        Some(Self::Arrange(ProfileId::Duo)),
        Some(Self::Arrange(ProfileId::Documents)),
        Some(Self::Arrange(ProfileId::Object)),
        None,
        Some(Self::Style(StyleId::Workbench)),
        Some(Self::Style(StyleId::Godot)),
        Some(Self::Style(StyleId::Blender)),
        Some(Self::Style(StyleId::Linear)),
        None,
        Some(Self::Colors(ColorsId::Workbench)),
        Some(Self::Colors(ColorsId::Godot)),
        Some(Self::Colors(ColorsId::Blender)),
        Some(Self::Colors(ColorsId::Linear)),
        Some(Self::Colors(ColorsId::Catppuccin)),
        Some(Self::Colors(ColorsId::Own)),
        None,
        Some(Self::Mode(Mode::Dark)),
        Some(Self::Mode(Mode::Light)),
        Some(Self::Mode(Mode::System)),
        None,
        Some(Self::TextSize(theme::TextSize::Small)),
        Some(Self::TextSize(theme::TextSize::Normal)),
        Some(Self::TextSize(theme::TextSize::Large)),
        Some(Self::TextSize(theme::TextSize::Larger)),
        None,
        Some(Self::Density(theme::Density::Compact)),
        Some(Self::Density(theme::Density::Normal)),
        Some(Self::Density(theme::Density::Airy)),
        None,
        Some(Self::Keymap(KeymapId::Godot)),
        Some(Self::Keymap(KeymapId::Workbench)),
    ];

    pub fn all() -> impl Iterator<Item = Self> {
        Self::MENU.iter().flatten().copied()
    }

    pub fn label(self) -> String {
        match self {
            Self::Save => "Enregistrer la scène".into(),
            Self::SaveAs => "Enregistrer la scène sous…".into(),
            Self::SaveAll => "Enregistrer toutes les scènes".into(),
            Self::QuickOpen => "Ouverture rapide…".into(),
            Self::QuickOpenScene => "Ouverture rapide d’une scène…".into(),
            Self::QuickOpenScript => "Ouverture rapide d’un script…".into(),
            Self::CutNodes => "Couper les nœuds".into(),
            Self::CopyNodes => "Copier les nœuds".into(),
            Self::PasteNodes => "Coller comme enfant".into(),
            Self::PasteBeside => "Coller à côté".into(),
            Self::MoveNodeUp => "Monter le nœud".into(),
            Self::MoveNodeDown => "Descendre le nœud".into(),
            Self::NewFolder => "Nouveau dossier…".into(),
            Self::NewScene => "Nouvelle scène".into(),
            Self::NewSceneFile => "Nouvelle scène ici…".into(),
            Self::NewScriptFile => "Nouveau script…".into(),
            Self::NewShaderFile => "Nouveau shader…".into(),
            Self::ImportSettings => "Réglages d’import".into(),
            Self::AddFavorite => "Ajouter aux favoris".into(),
            Self::RemoveFavorite => "Retirer des favoris".into(),
            Self::RenameFile => "Renommer le fichier…".into(),
            Self::DeleteFile => "Mettre le fichier à la corbeille…".into(),
            Self::OpenProject => "Ouvrir un projet…".into(),
            Self::NewProject => "Nouveau projet…".into(),
            Self::Quit => "Quitter GDSuite Workbench".into(),
            Self::CloseScene => "Fermer la scène".into(),
            Self::ReopenScene => "Rouvrir la scène fermée".into(),
            Self::OpenScene => "Ouvrir une scène…".into(),
            Self::NextScene => "Scène suivante".into(),
            Self::PreviousScene => "Scène précédente".into(),
            Self::ShowView => "Afficher la vue 2D ou 3D".into(),
            Self::ShowScript => "Afficher les scripts".into(),
            Self::ShowGame => "Afficher le jeu lancé".into(),
            Self::ProjectSettings => "Paramètres du projet…".into(),
            Self::Layouts => "Apparence, dispositions et panneaux…".into(),
            Self::DistractionFree => "Mode sans distraction".into(),
            Self::BottomPanel => "Panneau du bas".into(),
            Self::LeftPanels => "Panneaux de gauche".into(),
            Self::RightPanels => "Panneaux de droite".into(),
            Self::FullScreen => "Plein écran".into(),
            Self::ToggleVisibility => "Afficher ou masquer le nœud".into(),
            Self::LockNodes => "Verrouiller les nœuds".into(),
            Self::UnlockNodes => "Déverrouiller les nœuds".into(),
            Self::GroupNodes => "Regrouper les enfants".into(),
            Self::UngroupNodes => "Ne plus regrouper les enfants".into(),
            Self::CopyNodePath => "Copier le chemin du nœud".into(),
            Self::FilterNodes => "Filtrer les nœuds".into(),
            Self::LocalSpace => "Coordonnées locales".into(),
            Self::Snap => "Utiliser le magnétisme".into(),
            Self::SmartSnap => "Utiliser le magnétisme intelligent".into(),
            Self::GridSnap => "Aimanter à la grille".into(),
            Self::SnapSettings => "Régler le magnétisme…".into(),
            Self::SnapToFloor => "Poser au sol".into(),
            Self::ShowOrigin => "Afficher l’origine".into(),
            Self::ShowGrid => "Afficher la grille".into(),
            Self::PreviewSun => "Soleil d’aperçu".into(),
            Self::PreviewEnvironment => "Environnement d’aperçu".into(),
            Self::DaylightSettings => "Régler le soleil et l’environnement…".into(),
            Self::PlayAnimation => "Lire l’animation".into(),
            Self::StopAnimation => "Arrêter l’animation".into(),
            Self::Undo => "Annuler".into(),
            Self::Redo => "Rétablir".into(),
            Self::Duplicate => "Dupliquer".into(),
            Self::Delete => "Supprimer".into(),
            Self::Rename => "Renommer".into(),
            Self::BatchRename => "Renommer en lot…".into(),
            Self::ChangeType => "Changer le type…".into(),
            Self::MakeRoot => "Définir comme racine de la scène".into(),
            Self::SaveBranch => "Enregistrer la branche comme scène…".into(),
            Self::UniqueName => "Nom unique dans la scène (%)".into(),
            Self::ShowInFiles => "Montrer dans les fichiers".into(),
            Self::AddNode => "Ajouter un nœud…".into(),
            Self::CreateNode => "Créer un nœud de n’importe quelle classe…".into(),
            Self::PlaceNode => "Placer un cube, une lumière…".into(),
            Self::Frame => "Cadrer la sélection".into(),
            Self::RestartPreview => "Relancer l’aperçu".into(),
            Self::Views(1) => "1 vue".into(),
            Self::Views(count) => format!("{count} vues"),
            Self::View(axis) => axis.label().into(),
            Self::FrameOrigin => "Centrer sur l’origine".into(),
            Self::TogglePanel(panel) => panel.label().into(),
            Self::NextSpace => "Espace de travail suivant".into(),
            Self::OpenAsText => "Ouvrir comme texte".into(),
            Self::ResetLayout => "Réinitialiser la disposition".into(),
            Self::Colors(ColorsId::Own) => "Mes couleurs".into(),
            Self::Colors(id) => format!("Couleurs {}", id.label()),
            Self::TextSize(size) => format!("Taille du texte {}", size.label().to_lowercase()),
            Self::Density(density) => format!("Densité {}", density.label().to_lowercase()),
            Self::Style(id) => format!("Style {}", id.label()),
            Self::Mode(mode) => format!("Mode {}", mode.label().to_lowercase().replace("macos", "macOS")),
            Self::Arrange(id) => format!("Disposition {}", id.label()),
            Self::Search => "Rechercher une commande…".into(),
            Self::Tool(Component::Position) => "Outil Déplacer".into(),
            Self::Tool(Component::Rotation) => "Outil Tourner".into(),
            Self::Tool(Component::Scale) => "Outil Échelle".into(),
            Self::Modal(Component::Position) => "Déplacer au pointeur".into(),
            Self::Modal(Component::Rotation) => "Tourner au pointeur".into(),
            Self::Modal(Component::Scale) => "Mettre à l’échelle au pointeur".into(),
            Self::Keymap(id) => id.label().into(),
            Self::Profile(id) => format!("Préréglage {}", id.label()),
            Self::OpenScript => "Ouvrir le script".into(),
            Self::AttachScript => "Attacher un script".into(),
            Self::SaveScript => "Enregistrer le script".into(),
            Self::FormatScript => "Formater le script".into(),
            Self::FindInScript => "Chercher dans le script".into(),
            Self::ReplaceInScript => "Remplacer dans le script".into(),
            Self::FindInFiles => "Chercher dans les fichiers…".into(),
            Self::ReplaceInFiles => "Remplacer dans les fichiers…".into(),
            Self::GotoLine => "Aller à la ligne".into(),
            Self::GotoFunction => "Aller à la fonction".into(),
            Self::GotoDefinition => "Aller à la définition".into(),
            Self::GoBack => "Revenir".into(),
            Self::NextScript => "Script suivant".into(),
            Self::PreviousScript => "Script précédent".into(),
            Self::CloseScript => "Fermer le script".into(),
            Self::RunProject => "Lancer le projet".into(),
            Self::RunScene => "Lancer la scène ouverte".into(),
            Self::RunTests => "Lancer les tests du projet".into(),
            Self::StopRun => "Arrêter le lancement".into(),
            Self::ExportProject => "Exporter le projet…".into(),
            Self::DebugPause => "Mettre le jeu en pause".into(),
            Self::DebugContinue => "Continuer le jeu".into(),
            Self::DebugStepOver => "Avancer d’une ligne".into(),
            Self::DebugStepInto => "Entrer dans la fonction".into(),
            Self::DebugStepOut => "Sortir de la fonction".into(),
            Self::ToggleBreakpoint => "Ajouter ou retirer un point d’arrêt".into(),
        }
    }

    /// What Godot does not have: these are in the Workbench menu, and the
    /// Godot interface shows none of them until they are asked for.
    pub fn extra(self) -> bool {
        matches!(
            self,
            Self::TogglePanel(Panel::Compare | Panel::Nodes) | Self::RunTests | Self::RestartPreview | Self::PlaceNode | Self::Modal(_) | Self::FormatScript | Self::NextSpace | Self::OpenAsText
        )
    }

    /// The menu this command is in, in the bar of an interface.
    pub fn menu_in(self, godot: bool) -> MenuName {
        if self.extra() {
            return MenuName::Workbench;
        }
        if !godot {
            return self.menu();
        }
        match self {
            // Godot keeps the history in its Scene menu.
            Self::Undo | Self::Redo | Self::NewSceneFile => MenuName::Scene,
            Self::OpenProject | Self::NewProject | Self::ExportProject | Self::ProjectSettings | Self::FindInFiles | Self::ReplaceInFiles | Self::ImportSettings => MenuName::Project,
            Self::Search | Self::TogglePanel(_) | Self::ShowView | Self::ShowScript | Self::ShowGame => MenuName::Editor,
            other => match other.menu() {
                MenuName::Game => MenuName::Debug,
                MenuName::Window => MenuName::Editor,
                menu => menu,
            },
        }
    }

    pub fn menu(self) -> MenuName {
        match self {
            Self::SaveAs | Self::SaveAll | Self::QuickOpen | Self::QuickOpenScene | Self::QuickOpenScript => MenuName::Scene,
            Self::CutNodes | Self::CopyNodes | Self::PasteNodes | Self::PasteBeside | Self::MoveNodeUp | Self::MoveNodeDown => MenuName::Edit,
            Self::NewScene | Self::OpenScene | Self::ReopenScene | Self::CloseScene | Self::NextScene | Self::PreviousScene => MenuName::Scene,
            Self::ProjectSettings | Self::Layouts | Self::DistractionFree | Self::BottomPanel | Self::LeftPanels | Self::RightPanels | Self::FullScreen => MenuName::Window,
            Self::ShowView | Self::ShowScript | Self::ShowGame | Self::LocalSpace | Self::Snap | Self::SmartSnap | Self::GridSnap | Self::SnapSettings | Self::SnapToFloor | Self::ShowOrigin | Self::ShowGrid | Self::PreviewSun | Self::PreviewEnvironment | Self::DaylightSettings => MenuName::View,
            Self::LockNodes | Self::UnlockNodes | Self::GroupNodes | Self::UngroupNodes | Self::ToggleVisibility | Self::CopyNodePath | Self::FilterNodes | Self::PlayAnimation | Self::StopAnimation => MenuName::Edit,
            Self::Quit => MenuName::App,
            Self::RunProject
            | Self::RunScene
            | Self::RunTests
            | Self::StopRun
            | Self::ExportProject
            | Self::DebugPause
            | Self::DebugContinue
            | Self::DebugStepOver
            | Self::DebugStepInto
            | Self::DebugStepOut
            | Self::ToggleBreakpoint => MenuName::Game,
            Self::OpenProject | Self::NewProject | Self::Save | Self::SaveScript => MenuName::Scene,
            Self::NewFolder
            | Self::NewSceneFile
            | Self::NewScriptFile
            | Self::NewShaderFile
            | Self::RenameFile
            | Self::ImportSettings
            | Self::AddFavorite
            | Self::RemoveFavorite
            | Self::DeleteFile => MenuName::Files,
            Self::Undo
            | Self::Redo
            | Self::Search
            | Self::Duplicate
            | Self::Delete
            | Self::Rename
            | Self::BatchRename
            | Self::ChangeType
            | Self::MakeRoot
            | Self::SaveBranch
            | Self::UniqueName
            | Self::ShowInFiles
            | Self::AddNode
            | Self::CreateNode
            | Self::PlaceNode
            | Self::OpenScript
            | Self::AttachScript
            | Self::FormatScript
            | Self::FindInScript
            | Self::ReplaceInScript
            | Self::FindInFiles
            | Self::ReplaceInFiles
            | Self::GotoLine
            | Self::GotoFunction
            | Self::GotoDefinition
            | Self::GoBack
            | Self::NextScript
            | Self::PreviousScript
            | Self::CloseScript
            | Self::Modal(_) => {
                MenuName::Edit
            }
            Self::Frame | Self::FrameOrigin | Self::Views(_) | Self::View(_) | Self::RestartPreview | Self::Tool(_) => MenuName::View,
            Self::OpenAsText => MenuName::Files,
            Self::NextSpace | Self::TogglePanel(_) | Self::ResetLayout => MenuName::Window,
            Self::Profile(_) | Self::Arrange(_) | Self::Style(_) | Self::Colors(_) | Self::Mode(_) | Self::TextSize(_) | Self::Density(_) | Self::Keymap(_) => MenuName::Look,
        }
    }

    /// These commands also work from text fields.
    pub(crate) fn global(self) -> bool {
        // Outside macOS, no text has the keys of full screen. On macOS, they search in a script.
        matches!(self, Self::Quit | Self::OpenProject | Self::NewProject | Self::NextSpace) || self.menu() == MenuName::Game || self == Self::FullScreen && !crate::keys::MAC
    }

    /// Where the keys of a command work. Godot gives some keys one meaning in its
    /// script editor or animation player and another one elsewhere.
    fn context(self) -> Option<&'static str> {
        match self {
            _ if self.global() => None,
            Self::CloseScript | Self::PreviousScript | Self::NextScript | Self::FindInScript | Self::NewScriptFile | Self::GotoLine => Some("Workbench && !typing && scripts"),
            Self::CloseScene | Self::ProjectSettings | Self::FilterNodes | Self::NewScene | Self::LockNodes | Self::UnlockNodes | Self::GroupNodes | Self::UngroupNodes => Some("Workbench && !typing && !scripts"),
            // Their keys outside macOS also restart particles and add an empty frame.
            Self::ReplaceInScript | Self::GoBack if !crate::keys::MAC => Some("Workbench && !typing && scripts"),
            Self::PlayAnimation | Self::StopAnimation => Some("Workbench && !typing && animation"),
            _ => Some(BINDING_CONTEXT),
        }
    }

    /// The shortcuts in `keymap`, as gpui keystrokes of macOS: `keys::local` has
    /// those of the other systems. The first one is shown in menus.
    pub fn shortcuts(self, keymap: KeymapId) -> &'static [&'static str] {
        self.shortcuts_on(crate::keys::MAC, keymap)
    }

    fn shortcuts_on(self, mac: bool, keymap: KeymapId) -> &'static [&'static str] {
        let godot = keymap == KeymapId::Godot;
        match self {
            Self::Save => &["cmd-s"],
            Self::SaveAs => &["cmd-shift-s"],
            Self::SaveAll => &["cmd-alt-shift-s"],
            // On macOS, Godot replaces ⌥⇧O, which types a letter.
            Self::QuickOpen => &["ctrl-cmd-o", "cmd-p"],
            Self::QuickOpenScene => &["cmd-shift-o"],
            Self::QuickOpenScript => &["cmd-alt-o"],
            Self::CutNodes => &["cmd-x"],
            Self::CopyNodes => &["cmd-c"],
            Self::PasteNodes => &["cmd-v"],
            Self::PasteBeside => &["cmd-shift-v"],
            Self::MoveNodeUp => &["cmd-up"],
            Self::MoveNodeDown => &["cmd-down"],
            Self::Quit => &["cmd-q"],
            // Godot's on macOS, then its keys on the other systems, which are free here.
            Self::RunProject if godot => &["cmd-b", "f5"],
            Self::RunScene if godot => &["cmd-r", "f6"],
            Self::StopRun if godot => &["cmd-.", "f8"],
            Self::DebugPause if godot => &["ctrl-cmd-y", "f7"],
            Self::RunProject => &["f5"],
            Self::RunScene => &["f6"],
            Self::StopRun => &["f8"],
            Self::NextScene => &["ctrl-tab"],
            Self::PreviousScene => &["ctrl-shift-tab"],
            // Godot closes a scene with Ctrl+Shift+W there, and only a script with Ctrl+W.
            Self::CloseScene if !mac => &["cmd-shift-w", "cmd-w"],
            Self::CloseScene | Self::CloseScript => &["cmd-w"],
            Self::ReopenScene => &["cmd-shift-t"],
            Self::OpenScene => &["cmd-o"],
            Self::ShowView => &["ctrl-cmd-2", "ctrl-cmd-1"],
            Self::ShowScript => &["ctrl-cmd-3"],
            Self::ShowGame => &["ctrl-cmd-4"],
            Self::ProjectSettings => &["cmd-shift-,"],
            Self::Layouts => &["cmd-,"],
            Self::DistractionFree => &["cmd-shift-d"],
            Self::BottomPanel => &["cmd-j"],
            Self::LeftPanels => &["ctrl-cmd-b"],
            Self::RightPanels => &["alt-cmd-b"],
            Self::FullScreen => &["ctrl-cmd-f"],
            Self::ToggleVisibility => &["h"],
            Self::LockNodes => &["cmd-l"],
            Self::UnlockNodes => &["cmd-shift-l"],
            Self::GroupNodes => &["cmd-g"],
            Self::UngroupNodes => &["cmd-shift-g"],
            Self::CopyNodePath => &["cmd-shift-c"],
            Self::FilterNodes => &["cmd-f"],
            Self::LocalSpace => &["t"],
            Self::Snap => &["y"],
            Self::SmartSnap => &["shift-s"],
            Self::GridSnap => &["shift-g"],
            Self::ShowGrid => &["#"],
            Self::SnapToFloor => &["pagedown"],
            Self::ShowOrigin | Self::SnapSettings | Self::PreviewSun | Self::PreviewEnvironment | Self::DaylightSettings => &[],
            Self::PlayAnimation if godot => &["d"],
            Self::StopAnimation if godot => &["s"],
            Self::NewScene | Self::NewScriptFile => &["cmd-n"],
            Self::NewSceneFile => &[],
            Self::OpenProject if godot => &["ctrl-alt-cmd-q"],
            Self::DebugContinue => &["f12"],
            Self::DebugStepOver => &["f10"],
            Self::DebugStepInto => &["f11"],
            Self::DebugStepOut => &["alt-f11"],
            // Godot's on macOS, then its key on the other systems.
            Self::ToggleBreakpoint if !mac => &["f9"],
            Self::ToggleBreakpoint => &["cmd-shift-b", "f9"],
            Self::NewFolder
            | Self::PlayAnimation
            | Self::StopAnimation
            | Self::NewShaderFile
            | Self::RenameFile
            | Self::ImportSettings
            | Self::AddFavorite
            | Self::RemoveFavorite
            | Self::DeleteFile
            | Self::RunTests
            | Self::ExportProject
            | Self::DebugPause
            | Self::RestartPreview
            | Self::OpenProject | Self::NewProject => &[],
            Self::NextSpace => &["cmd-e"],
            Self::OpenScript => &["cmd-enter"],
            Self::Undo => &["cmd-z"],
            Self::Redo if !mac => &["cmd-shift-z", "ctrl-y"],
            Self::Redo => &["cmd-shift-z"],
            Self::Rename if !mac => &["f2"],
            Self::Rename if godot => &["enter", "f2"],
            // Godot has another key on macOS.
            Self::BatchRename if godot && mac => &["shift-enter"],
            Self::BatchRename => &["shift-f2"],
            Self::ChangeType | Self::MakeRoot | Self::SaveBranch | Self::UniqueName | Self::ShowInFiles => &[],
            Self::Rename => &["f2"],
            Self::FormatScript => &["alt-shift-f"],
            Self::FindInScript => &["cmd-f"],
            Self::ReplaceInScript => &["cmd-alt-f"],
            Self::FindInFiles => &["cmd-shift-f"],
            Self::ReplaceInFiles => &["cmd-shift-r"],
            Self::GotoLine if !mac => &["cmd-g"],
            Self::GotoLine => &["cmd-l"],
            Self::GotoFunction => &["ctrl-cmd-j"],
            Self::GoBack => &["alt-cmd-left", "ctrl-cmd-left"],
            Self::NextScript => &["cmd-shift-."],
            Self::PreviousScript => &["cmd-shift-,"],
            Self::Frame => &["f"],
            Self::FrameOrigin => &["o"],
            Self::Views(1) => &["cmd-1"],
            Self::Views(2) => &["cmd-2"],
            Self::Views(4) => &["cmd-4"],
            Self::Duplicate if godot => &["cmd-d"],
            Self::Duplicate => &["shift-d", "cmd-d"],
            Self::Delete if godot => &["delete", "backspace", "cmd-backspace"],
            Self::Delete => &["x", "delete", "backspace"],
            Self::AddNode if godot => &["cmd-a"],
            Self::AddNode => &["shift-a"],
            Self::CreateNode if godot => &[],
            Self::PlaceNode => &[],
            Self::CreateNode => &["cmd-shift-a"],
            Self::Search if godot => &["cmd-shift-p", "f3"],
            Self::Search => &["f3", "cmd-shift-p"],
            Self::Tool(Component::Position) if godot => &["w"],
            Self::Tool(Component::Rotation) if godot => &["e"],
            Self::Tool(Component::Scale) if godot => &["r"],
            // Godot has these gestures (`spatial_editor/instant_translate`…) without a default key.
            Self::Modal(Component::Position) if !godot => &["g"],
            Self::Modal(Component::Rotation) if !godot => &["r"],
            Self::Modal(Component::Scale) if !godot => &["s"],
            Self::Modal(_)
            | Self::Tool(_)
            | Self::Views(_)
            // Godot uses the numeric keypad, which GPUI reads as the other digits.
            | Self::View(_)
            | Self::TogglePanel(_)
            | Self::OpenAsText
            | Self::ResetLayout
            | Self::Colors(_)
            | Self::Keymap(_)
            | Self::Profile(_)
            | Self::Arrange(_)
            | Self::Style(_)
            | Self::Mode(_)
            | Self::TextSize(_)
            | Self::Density(_)
            | Self::AttachScript
            | Self::SaveScript
            | Self::GotoDefinition => &[],
        }
    }
}

/// For each character of a shortcut, the key of the current keyboard layout
/// that macOS uses for it. On French AZERTY, ⌘1 is pressed as ⌘& and shown so,
/// as other Mac apps do. Letters keep their key.
#[derive(Default)]
pub(super) struct KeyEquivalents(Vec<(char, char)>);

impl KeyEquivalents {
    pub(super) fn current(cx: &App) -> Self {
        let pairs = cx
            .keyboard_mapper()
            .get_key_equivalents()
            .map(|map| map.iter().map(|(from, to)| (*from, *to)).collect())
            .unwrap_or_default();
        Self(pairs)
    }

    /// `keys` with its last key replaced by the layout's, for example cmd-&
    /// for cmd-1. A character alone stays: it is the one the keyboard types.
    pub(super) fn apply(&self, keys: &str) -> String {
        let (modifiers, key) = match keys.rfind('-') {
            Some(index) if index + 1 < keys.len() => keys.split_at(index + 1),
            _ => return keys.to_owned(),
        };
        let mut chars = key.chars();
        match (chars.next(), chars.next()) {
            (Some(only), None) => self.0.iter().find(|(from, _)| *from == only)
                .map_or_else(|| keys.to_owned(), |(_, mapped)| format!("{modifiers}{mapped}")),
            _ => keys.to_owned(),
        }
    }
}

pub(super) fn bindings(keymap: KeymapId, equivalents: &KeyEquivalents, cx: &App) -> Vec<KeyBinding> {
    Command::all()
        .filter(|command| !(crate::mutants::on("undo-key") && matches!(command, Command::Undo)))
        .flat_map(|command| {
            let context: Option<std::rc::Rc<_>> = command.context().map(|text| KeyBindingContextPredicate::parse(text).unwrap().into());
            command.shortcuts(keymap).iter().map(move |keys| {
                let context = context.clone();
                KeyBinding::load(
                    &equivalents.apply(&crate::keys::local(keys)), Box::new(RunCommand(command)), context, false, None, cx,
                )
                .expect("valid built-in shortcut")
            })
        })
        .collect()
}

/// The menu bar. `checked` tells which panels are shown and which theme is in use.
pub fn menus(godot: bool, checked: impl Fn(Command) -> bool) -> Vec<Menu> {
    fn entries(name: MenuName, godot: bool, checked: &impl Fn(Command) -> bool) -> Vec<MenuItem> {
            let mut items = Vec::new();
            let mut separator = false;
            for entry in Command::MENU {
                match entry {
                    None => separator = true,
                    Some(command) if command.menu_in(godot) == name => {
                        if std::mem::take(&mut separator) && !items.is_empty() {
                            items.push(MenuItem::separator());
                        }
                        items.push(
                            MenuItem::action(command.label(), RunCommand(*command))
                                .checked(checked(*command)),
                        );
                    }
                    Some(_) => {}
                }
            }
            let inside = name.inside(godot);
            if !inside.is_empty() {
                items.push(MenuItem::separator());
                items.extend(inside.iter().map(|&name| MenuItem::submenu(Menu::new(name.label()).items(entries(name, godot, checked)))));
            }
            items
    }
    MenuName::bar(godot).iter().map(|&name| Menu::new(name.label()).items(entries(name, godot, &checked))).collect()
}

impl Workbench {
    /// Whether a text field takes the keys.
    pub(super) fn typing(&self) -> bool {
        self.rename_input.is_some()
            || self.number_input.is_some()
            || self.workspace_controls.name.is_some()
            || self.command_search.is_some()
            || self.node_classes.dialog.is_some()
            || self.sprites.cutter.is_some()
            || self.tree_tools.renaming.is_some()
            || self.modal_active()
            || self.script.editing
            || self.script.prompt_active
            || self.project.capturing()
    }

    pub(super) fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        // The dialog waits for an answer.
        if (self.external.asked.is_some() || self.node_classes.dialog.is_some() || self.tree_tools.renaming.is_some()) && command != Command::Quit {
            cx.propagate();
            return;
        }
        // A region is written as it changes: its edits can be undone, and saved.
        if self.sprites.cutter.as_ref().is_some_and(|cutter| !(cutter.live() && self.number_input.is_none() && matches!(command, Command::Undo | Command::Redo | Command::Save))) && command != Command::Quit {
            cx.propagate();
            return;
        }
        // The next key is for an action of the game, F5 included.
        if self.project.capturing() && command != Command::Quit {
            cx.propagate();
            return;
        }
        // A key pressed right after a field opened, before the window drew it,
        // still matches a shortcut: hand it to the field. Menus do nothing then.
        if self.script.editing {
            match command {
                Command::Undo | Command::Redo => {
                    self.script_undo(command == Command::Redo, window, cx);
                    return;
                }
                Command::Search => self.script.editing = false,
                Command::Save
                | Command::SaveAs
                | Command::SaveAll
                | Command::QuickOpen
                | Command::QuickOpenScene
                | Command::QuickOpenScript
                | Command::NextSpace
                | Command::SaveScript
                | Command::FormatScript
                | Command::FindInScript
                | Command::ReplaceInScript
                | Command::FindInFiles
                | Command::ReplaceInFiles
                | Command::GotoLine
                | Command::GotoFunction
                | Command::GotoDefinition
                | Command::GoBack
                | Command::NextScript
                | Command::PreviousScript
                | Command::CloseScript
                | Command::Quit
                | Command::OpenProject
                | Command::NewProject
                | Command::RunProject
                | Command::RunScene
                | Command::RunTests
                | Command::ExportProject
                | Command::StopRun
                | Command::DebugPause
                | Command::DebugContinue
                | Command::DebugStepOver
                | Command::DebugStepInto
                | Command::DebugStepOut
                | Command::ToggleBreakpoint
                | Command::OpenScript
                | Command::TogglePanel(_)
                | Command::ResetLayout
                | Command::Colors(_)
                | Command::Keymap(_)
                | Command::Profile(_)
                | Command::Arrange(_)
                | Command::Style(_)
                | Command::Mode(_)
                | Command::TextSize(_)
                | Command::Density(_)
                | Command::RestartPreview
                | Command::CloseScene
                | Command::ReopenScene
                | Command::OpenScene
                | Command::NewScene
                | Command::NextScene
                | Command::PreviousScene
                | Command::ShowView
                | Command::ShowScript
                | Command::ShowGame
                | Command::ProjectSettings
                | Command::Layouts
                | Command::DistractionFree
                | Command::BottomPanel
                | Command::LeftPanels
                | Command::RightPanels
                | Command::FullScreen
                | Command::Views(_)
                | Command::View(_) => {}
                // Keys typed before the window drew the editor: the editor takes them.
                _ => {
                    cx.propagate();
                    return;
                }
            }
        }
        if self.typing() && !self.script.editing && !command.global() {
            cx.propagate();
            return;
        }
        if self.command_waits(command, cx) {
            return;
        }
        if self.cells_command(command) {
            cx.notify();
            return;
        }
        // While painting, Godot's keys of the tile editor come before the tools',
        // and a key never deletes the whole layer.
        if self.painting() && !(self.tile_sets.active && command == Command::Delete) && matches!(command, Command::Tool(_) | Command::Modal(_) | Command::Delete) {
            cx.propagate();
            return;
        }
        // The keys of the tile editor that are also commands of the scene.
        if self.painting() && matches!(command, Command::PlayAnimation | Command::StopAnimation | Command::SnapToFloor) {
            cx.propagate();
            return;
        }
        if self.sprite_command(command, window.modifiers(), cx) {
            return;
        }
        match command {
            Command::Save | Command::SaveAll | Command::SaveScript if self.ask_before_saving(window, cx) => {}
            Command::Save => {
                let script = self.script_dirty();
                self.save();
                if script && self.save_scripts() {
                    // What follows says which other scenes changed with it.
                    let more = self.status.strip_prefix("Scène enregistrée.").unwrap_or_default().to_owned();
                    self.status = format!("Scène et scripts enregistrés.{more}");
                }
            }
            Command::SaveAs => self.ask_save_as(cx),
            Command::SaveAll => self.save_all(),
            Command::QuickOpen | Command::QuickOpenScene | Command::QuickOpenScript => self.open_quick(command, window, cx),
            Command::SaveScript => {
                self.save_script();
            }
            Command::OpenScript => self.open_node_script(cx),
            Command::AttachScript => self.attach_script(cx),
            Command::FormatScript => self.format_script(),
            Command::FindInScript => self.open_find(false),
            Command::ReplaceInScript => self.open_find(true),
            Command::FindInFiles => self.open_find_files(false, cx),
            Command::ReplaceInFiles => self.open_find_files(true, cx),
            Command::GotoLine => self.open_goto_line(),
            Command::GotoFunction => self.open_goto_function(),
            Command::GotoDefinition => self.go_to_definition(cx),
            Command::GoBack => self.go_back(cx),
            Command::NextScript | Command::PreviousScript => self.step_script(command == Command::NextScript),
            Command::CloseScript if self.panel_shown(self.script.panel()) => self.close_shown_script(),
            Command::CloseScript => {}
            Command::NewFolder => self.name_new_file(NewFile::Folder, cx),
            Command::NewSceneFile => self.name_new_file(NewFile::Scene(crate::projects::Root::default()), cx),
            Command::NewScriptFile => self.name_new_file(NewFile::Script, cx),
            Command::NewShaderFile => self.name_new_file(NewFile::Shader, cx),
            Command::RenameFile => {
                self.reveal_panel(Panel::Files, cx);
                self.name_file(FileName::Rename);
            }
            Command::ImportSettings => self.show_import(cx),
            Command::AddFavorite | Command::RemoveFavorite => {
                let chosen = self.files.chosen();
                self.mark_files(&chosen, command == Command::AddFavorite);
            }
            Command::ExportProject => self.show_export(cx),
            Command::DeleteFile => {
                self.reveal_panel(Panel::Files, cx);
                if let Err(error) = self.ask_deletion() {
                    self.status = error;
                }
            }
            Command::OpenProject => self.open_projects(false, window, cx),
            Command::NewProject => self.open_projects(true, window, cx),
            Command::Quit => self.quit(window, cx),
            Command::RunProject => self.launch(crate::launch::Target::Project, window, cx),
            Command::RunScene => self.launch(crate::launch::Target::Scene(self.scene.clone()), window, cx),
            Command::RunTests => self.launch(crate::launch::Target::Tests, window, cx),
            Command::StopRun => self.stop_launch(),
            Command::DebugPause | Command::DebugContinue | Command::DebugStepOver | Command::DebugStepInto | Command::DebugStepOut => self.debug(command),
            Command::ToggleBreakpoint => self.toggle_breakpoint(),
            Command::Undo | Command::Redo if self.export_active() => self.export_history(command == Command::Redo),
            Command::Undo | Command::Redo if self.import_active() => self.import_history(command == Command::Redo),
            Command::Undo | Command::Redo if self.audio_active() => self.audio_history(command == Command::Redo),
            Command::Undo | Command::Redo if self.project_active() => self.project_history(command == Command::Redo),
            Command::Undo | Command::Redo if self.batch_active(command == Command::Redo) => self.batch_history(command == Command::Redo, window, cx),
            Command::Undo | Command::Redo if self.files_active(command == Command::Redo) => self.files_history(command == Command::Redo),
            Command::Undo => self.history(false),
            Command::Redo => self.history(true),
            Command::Duplicate | Command::Delete if self.audio_active() => self.audio_command(command),
            Command::Duplicate => self.duplicate_selection(),
            Command::CutNodes => self.cut_nodes(),
            Command::CopyNodes => {
                self.copy_nodes();
            }
            Command::PasteNodes | Command::PasteBeside => self.paste_nodes(command == Command::PasteBeside),
            Command::MoveNodeUp | Command::MoveNodeDown => self.move_nodes(command == Command::MoveNodeUp),
            Command::Delete => {
                // Selected animation keys take precedence over the selected nodes.
                if !(self.delete_tiles() || self.panel_shown(Panel::Animation) && self.delete_keys()) {
                    self.delete_selection();
                }
            }
            Command::Rename => self.begin_rename(window, cx),
            Command::BatchRename => self.open_batch_rename(cx),
            Command::ChangeType => self.open_type_dialog(window, cx),
            Command::MakeRoot => self.try_tree(Self::make_root),
            Command::SaveBranch => self.ask_branch(cx),
            Command::UniqueName => self.try_tree(Self::toggle_unique),
            Command::ShowInFiles => self.show_instance_file(cx),
            Command::AddNode if crate::theme::godot() || self.document.is_empty() => self.open_create_dialog(window, cx),
            Command::AddNode | Command::PlaceNode => self.toggle_add_palette(window, cx),
            Command::CreateNode => self.open_create_dialog(window, cx),
            Command::NewScene => self.new_scene(),
            Command::RestartPreview => self.restart_preview(cx),
            Command::Frame => self.frame_view(),
            Command::Views(count) => self.set_view_count(count, window.scale_factor()),
            Command::View(axis) => self.set_view_axis(axis),
            Command::FrameOrigin => {
                if self.can_turn_view() {
                    self.send("frame_origin");
                }
            }
            Command::TogglePanel(panel) => self.toggle_panel(panel, cx),
            Command::ResetLayout => {
                self.reset_layout(cx);
            }
            Command::NextSpace => self.next_space(cx),
            Command::OpenAsText => self.open_as_text(cx),
            Command::Search => self.open_command_search(window, cx),
            Command::Tool(component) => self.set_component(component),
            Command::Modal(component) => self.begin_modal(component, window),
            Command::Keymap(id) => self.set_keymap(id),
            Command::CloseScene => {
                let closed = self.tabs.active;
                self.close_scene(closed);
            }
            Command::ReopenScene => self.reopen_scene(),
            Command::OpenScene => self.ask_for_scene(cx),
            Command::NextScene | Command::PreviousScene => self.step_scene(command == Command::NextScene),
            Command::ShowView => self.reveal_panel(Panel::Viewport, cx),
            Command::ShowScript => self.show_scripts(cx),
            Command::ShowGame => self.reveal_panel(Panel::Debugger, cx),
            Command::ProjectSettings => self.toggle_panel(Panel::Project, cx),
            Command::Layouts => self.toggle_layouts(window, cx),
            Command::DistractionFree => self.toggle_distraction_free(cx),
            Command::BottomPanel => self.toggle_bottom(cx),
            Command::LeftPanels => self.toggle_side(crate::layout::Side::Left, cx),
            Command::RightPanels => self.toggle_side(crate::layout::Side::Right, cx),
            Command::FullScreen => window.toggle_fullscreen(),
            Command::ToggleVisibility => {
                let path = self.selection.clone();
                self.toggle_node_visibility(&path);
            }
            Command::LockNodes | Command::UnlockNodes | Command::GroupNodes | Command::UngroupNodes => {
                let (mark, on) = Self::mark_command(command).expect("one of the four");
                let paths = self.selected_paths.to_vec();
                self.mark_nodes(&paths, mark, on);
            }
            Command::CopyNodePath => self.copy_node_path(cx),
            Command::FilterNodes => self.filter_nodes(window, cx),
            Command::LocalSpace => self.toggle_gizmo_space(),
            Command::Snap => self.toggle_snapping(),
            Command::SmartSnap => self.turn_canvas_snapping(crate::canvas_snapping::Switch::Smart),
            Command::GridSnap => self.turn_canvas_snapping(crate::canvas_snapping::Switch::Grid),
            Command::SnapSettings => self.snapping_shown = !self.snapping_shown,
            Command::SnapToFloor => self.snap_to_floor(),
            Command::ShowOrigin => {
                let (origin, grid) = self.layout.guides();
                self.show_guides(!origin, grid);
            }
            Command::ShowGrid => {
                let (origin, grid) = self.layout.guides();
                self.show_guides(origin, !grid);
            }
            Command::PreviewSun => self.toggle_daylight(true),
            Command::PreviewEnvironment => self.toggle_daylight(false),
            Command::DaylightSettings => self.daylight_shown = !self.daylight_shown && !self.canvas_scene(),
            Command::PlayAnimation => self.animation_play(cx),
            Command::StopAnimation => self.animation_stop(),
            Command::Profile(id) => {
                let (colors, _, keymap) = id.parts();
                self.set_colors(colors, cx);
                self.set_style(id.style());
                self.set_keymap(keymap);
                self.arrange(id, cx);
            }
            Command::Arrange(id) => self.arrange(id, cx),
            Command::Style(id) => self.set_style(id),
            Command::Mode(mode) => self.set_mode(mode, cx),
            Command::TextSize(size) => {
                theme::set_text_size(size);
                self.keep_room();
            }
            Command::Density(density) => {
                theme::set_density(density);
                self.keep_room();
            }
            Command::Colors(id) => self.set_colors(id, cx),
        }
        self.refresh_menus(cx);
        cx.notify();
    }

    /// Puts the panels as an interface does, with the style and colors in use.
    fn arrange(&mut self, id: ProfileId, cx: &mut Context<Self>) {
        theme::set_godot(id == ProfileId::Godot);
        self.files.set_view(id.tree(), self.files.large);
        if let Err(error) = self.layout.set_interface(id) {
            self.status = format!("Impossible d’enregistrer la disposition. {error}");
        }
        // The rounding to the pixel depends on the interface.
        self.send_canvas_snapping();
        self.choose_layout(id.parts().1, cx);
    }

    fn set_colors(&mut self, id: ColorsId, cx: &mut Context<Self>) {
        theme::set(id);
        crate::script::component::paint(cx);
        if let Err(error) = self.layout.set_colors(id) {
            self.status = format!("Impossible d’enregistrer les couleurs. {error}");
        }
    }

    fn set_style(&mut self, id: StyleId) {
        theme::set_style(id);
        if let Err(error) = self.layout.set_style(id) {
            self.status = format!("Impossible d’enregistrer le style. {error}");
        }
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        theme::set_mode(mode);
        crate::script::component::paint(cx);
        if let Err(error) = self.layout.set_mode(mode) {
            self.status = format!("Impossible d’enregistrer le mode. {error}");
        }
    }

    fn keep_room(&mut self) {
        if let Err(error) = self.layout.set_room(theme::text_size(), theme::density()) {
            self.status = format!("Impossible d’enregistrer la taille du texte. {error}");
        }
    }

    /// Brings back a preset the user saved.
    pub(crate) fn use_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(look) = self.layout.preset(name).cloned() else { return };
        if let Some(own) = look.own {
            theme::set_own(own);
            // Written with the colors, just after.
            self.layout.set_own(own, false).ok();
        }
        self.set_colors(look.colors, cx);
        self.set_style(look.style);
        self.set_keymap(look.keymap);
        self.arrange(look.interface, cx);
        if self.layout.has(&look.layout) {
            self.choose_layout(&look.layout, cx);
        }
        self.refresh_menus(cx);
        cx.notify();
    }

    /// The new shortcuts are bound when the menus are set again.
    fn set_keymap(&mut self, id: KeymapId) {
        if let Err(error) = self.layout.set_keymap(id) {
            self.status = format!("Impossible d’enregistrer les raccourcis. {error}");
        }
    }

    pub(super) fn keymap(&self) -> KeymapId {
        self.layout.keymap()
    }

    /// The first shortcut of `command`, as the system writes it.
    pub(super) fn shortcut_text(&self, command: Command) -> Option<String> {
        let keys = command.shortcuts(self.keymap()).first()?;
        Some(crate::keys::display(&self.key_equivalents.apply(&crate::keys::local(keys))))
    }

    /// A button's tooltip: Godot's words, then the shortcut, as Godot shows it.
    pub(super) fn tip(&self, label: &str, command: Command) -> String {
        match self.shortcut_text(command) {
            Some(shortcut) => format!("{label} ({shortcut})"),
            None => label.to_owned(),
        }
    }

    pub(super) fn toggle_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.panel_shown(panel) {
            self.update_layout(cx, |layout| layout.toggle(panel));
        } else {
            self.reveal_panel(panel, cx);
        }
    }

    /// Binds the keymap and sets the menu bar again when the shown panels, the
    /// theme, the layout or the keymap change.
    pub(super) fn refresh_menus(&mut self, cx: &mut App) {
        let shown: Vec<Panel> = Panel::ALL.into_iter().filter(|panel| self.panel_shown(*panel)).collect();
        let state = MenuState {
            godot: theme::godot(),
            interface: self.layout.interface(),
            shown,
            look: self.layout.look(),
            mode: theme::mode(),
            room: (theme::text_size(), theme::density()),
            layout: self.layout.active().to_owned(),
            keymap: self.keymap(),
            guides: self.layout.guides(),
            daylight: (self.layout.daylight().sun, self.layout.daylight().environment),
            snap: self.layout.snapping().on,
            canvas: self.canvas_scene().then(|| self.layout.canvas_snapping()).map(|snapping| (snapping.smart, snapping.grid, snapping.grid_visible())),
            view: self.view_axis(),
            keyboard: cx.keyboard_layout().id().to_owned(),
        };
        if self.menu_state.as_ref() == Some(&state) {
            return;
        }
        if self.menu_state.as_ref().is_none_or(|old| old.keymap != state.keymap || old.keyboard != state.keyboard) {
            self.key_equivalents = KeyEquivalents::current(cx);
            let keymap = cx.key_bindings();
            let component_bindings = keymap.borrow().bindings()
                .filter(|binding| !binding.action().as_any().is::<RunCommand>())
                .cloned()
                .collect::<Vec<_>>();
            cx.clear_key_bindings();
            let command_bindings = bindings(state.keymap, &self.key_equivalents, cx);
            cx.bind_keys(component_bindings.into_iter().chain(command_bindings));
        }
        // macOS menus show the shortcuts bound when they are set.
        cx.set_menus(menus(state.godot, |command| state.checks(command)));
        self.menu_state = Some(state);
    }
}

/// What the menu bar shows besides the commands.
#[derive(PartialEq)]
pub struct MenuState {
    /// The menus of Godot's interface, or the Workbench's.
    godot: bool,
    interface: ProfileId,
    shown: Vec<Panel>,
    look: Look,
    mode: Mode,
    /// The size of the text, then the density.
    room: (theme::TextSize, theme::Density),
    layout: String,
    keymap: KeymapId,
    /// Whether the 3D views show the origin, then the grid.
    guides: (bool, bool),
    /// The preview sun, then the preview environment.
    daylight: (bool, bool),
    snap: bool,
    /// In a 2D scene: the smart snap, the one of the grid, and whether the grid shows.
    canvas: Option<(bool, bool, bool)>,
    /// How the active view looks at the scene.
    view: ViewAxis,
    /// The keyboard layout, whose keys the shortcuts use.
    keyboard: String,
}

impl MenuState {
    pub(super) fn checks(&self, command: Command) -> bool {
        match command {
            Command::TogglePanel(panel) => self.shown.contains(&panel),
            Command::Colors(id) => id == self.look.colors,
            Command::Style(id) => id == self.look.style,
            Command::Mode(mode) => mode == self.mode,
            Command::TextSize(size) => size == self.room.0,
            Command::Density(density) => density == self.room.1,
            Command::Arrange(id) => id == self.interface,
            Command::Keymap(id) => id == self.keymap,
            Command::ShowOrigin => self.guides.0,
            Command::ShowGrid => self.canvas.map_or(self.guides.1, |canvas| canvas.2),
            Command::SmartSnap => self.canvas.is_some_and(|canvas| canvas.0),
            Command::GridSnap => self.canvas.is_some_and(|canvas| canvas.1),
            Command::PreviewSun => self.daylight.0,
            Command::PreviewEnvironment => self.daylight.1,
            Command::Snap => self.snap,
            Command::View(axis) => axis == self.view,
            Command::Profile(id) => self.look.is(id),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn every_command_has_one_menu_entry_and_distinct_shortcuts() {
        let mut seen = HashMap::new();
        for command in Command::all() {
            assert!(seen.insert(command, ()).is_none(), "{command:?} is listed twice");
        }
        for keymap in KeymapId::ALL {
            let mut keys = HashMap::new();
            for command in Command::all() {
                assert!(!command.label().is_empty());
                for key in command.shortcuts_on(true, keymap) {
                    gpui::Keystroke::parse(key).unwrap_or_else(|_| panic!("{key} parses"));
                    // One key may do one thing in the scripts, and another one out of them.
                    let places: &[&str] = match command.context() {
                        Some(context) if context.ends_with("&& scripts") => &["scripts"],
                        Some(context) if context.ends_with("!scripts") => &["scene"],
                        _ => &["scripts", "scene"],
                    };
                    for place in places {
                        if let Some(other) = keys.insert((*place, *key), command) {
                            panic!("{key} runs both {other:?} and {command:?} in {keymap:?}");
                        }
                    }
                }
            }
        }
        // Each keymap keeps the habits of its editor.
        assert_eq!(Command::AddNode.shortcuts_on(true, KeymapId::Godot), ["cmd-a"]);
        assert_eq!(Command::AddNode.shortcuts_on(true, KeymapId::Workbench), ["shift-a"]);
        assert_eq!(Command::Search.shortcuts_on(true, KeymapId::Workbench)[0], "f3");
        assert_eq!(Command::Tool(Component::Rotation).shortcuts_on(true, KeymapId::Godot), ["e"]);
        let state = MenuState {
            godot: true,
            interface: ProfileId::Godot,
            shown: vec![],
            look: Look::of(ProfileId::Godot),
            mode: Mode::Dark,
            room: Default::default(),
            layout: STOCK.into(),
            keymap: KeymapId::Godot,
            guides: (true, false),
            daylight: (true, true),
            snap: false,
            canvas: None,
            view: ViewAxis::Top,
            keyboard: String::new(),
        };
        assert!(state.checks(Command::Profile(ProfileId::Godot)));
        // Another color, and it is no longer the preset.
        assert!(!Look { colors: ColorsId::Linear, ..Look::of(ProfileId::Godot) }.is(ProfileId::Godot));
        assert!(!state.checks(Command::Profile(ProfileId::Workbench)));
        assert!(state.checks(Command::ShowOrigin) && !state.checks(Command::ShowGrid));
    }

    #[test]
    fn menus_follow_the_list_without_empty_menus_or_leading_separators() {
        let menus = super::menus(false, |command| command == Command::TogglePanel(Panel::Viewport));
        assert_eq!(menus.len(), MenuName::bar(false).len());
        for menu in &menus {
            assert!(!menu.items.is_empty(), "{} is empty", menu.name);
            assert!(!matches!(menu.items.first(), Some(MenuItem::Separator)));
            assert!(!matches!(menu.items.last(), Some(MenuItem::Separator)));
        }
        let window = menus.iter().find(|menu| menu.name == MenuName::Window.label()).unwrap();
        let checked: Vec<_> = window
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, checked: true, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(checked, ["Vue 3D"]);
        let themes = super::menus(false, |command| command == Command::Colors(ColorsId::Godot));
        let window = themes.iter().find(|menu| menu.name == MenuName::Window.label()).unwrap();
        let look = window.items.iter().find_map(|item| match item {
            MenuItem::Submenu(menu) if menu.name == "Apparence" => Some(menu),
            _ => None,
        });
        assert!(look.unwrap().items.iter().any(|item| matches!(item, MenuItem::Action { name, checked: true, .. } if name == "Couleurs Godot")));
    }

    /// The names of a menu and of its submenus.
    fn names(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .flat_map(|item| match item {
                MenuItem::Action { name, .. } => vec![name.to_string()],
                MenuItem::Submenu(menu) => names(&menu.items),
                _ => vec![],
            })
            .collect()
    }

    #[test]
    fn both_menu_bars_hold_every_command_once_and_keep_the_extra_tools_apart() {
        for godot in [false, true] {
            let menus = super::menus(godot, |_| false);
            let mut listed: Vec<String> = menus.iter().flat_map(|menu| names(&menu.items)).collect();
            let mut commands: Vec<String> = Command::all().map(Command::label).collect();
            listed.sort();
            commands.sort();
            assert_eq!(listed, commands, "godot {godot}");
            let extra = menus.last().unwrap();
            assert_eq!(extra.name, "Workbench");
            for command in Command::all().filter(|command| command.extra()) {
                assert!(names(&extra.items).contains(&command.label()), "{command:?}");
            }
        }
        let godot: Vec<_> = super::menus(true, |_| false).iter().map(|menu| menu.name.to_string()).collect();
        assert_eq!(godot, ["GDSuite Workbench", "Scène", "Projet", "Déboguer", "Éditeur", "Workbench"]);
    }

    /// The shortcuts of Godot 4.8 on macOS, read from the `ED_SHORTCUT` and
    /// `ED_SHORTCUT_OVERRIDE` lines of its sources, for each command of
    /// Workbench that Godot has too.
    #[test]
    fn the_godot_keymap_has_the_shortcuts_of_godot_on_macos() {
        let shortcuts = [
            ("editor/save_scene", "cmd-s", Command::Save),
            ("editor/save_scene_as", "cmd-shift-s", Command::SaveAs),
            ("editor/save_all_scenes", "cmd-alt-shift-s", Command::SaveAll),
            ("editor/quick_open", "ctrl-cmd-o", Command::QuickOpen),
            ("editor/quick_open_scene", "cmd-shift-o", Command::QuickOpenScene),
            ("editor/quick_open_script", "cmd-alt-o", Command::QuickOpenScript),
            ("scene_tree/cut_node", "cmd-x", Command::CutNodes),
            ("scene_tree/copy_node", "cmd-c", Command::CopyNodes),
            ("scene_tree/paste_node", "cmd-v", Command::PasteNodes),
            ("scene_tree/paste_node_as_sibling", "cmd-shift-v", Command::PasteBeside),
            ("scene_tree/move_up", "cmd-up", Command::MoveNodeUp),
            ("scene_tree/move_down", "cmd-down", Command::MoveNodeDown),
            ("editor/open_scene", "cmd-o", Command::OpenScene),
            ("editor/new_scene", "cmd-n", Command::NewScene),
            ("editor/close_scene", "cmd-w", Command::CloseScene),
            ("editor/reopen_closed_scene", "cmd-shift-t", Command::ReopenScene),
            ("editor/next_tab", "ctrl-tab", Command::NextScene),
            ("editor/prev_tab", "ctrl-shift-tab", Command::PreviousScene),
            ("ui_undo", "cmd-z", Command::Undo),
            ("ui_redo", "cmd-shift-z", Command::Redo),
            ("editor/file_quit", "cmd-q", Command::Quit),
            ("editor/quit_to_project_list", "ctrl-alt-cmd-q", Command::OpenProject),
            ("editor/project_settings", "cmd-shift-,", Command::ProjectSettings),
            ("editor/editor_settings", "cmd-,", Command::Layouts),
            ("editor/command_palette", "cmd-shift-p", Command::Search),
            ("editor/distraction_free_mode", "cmd-shift-d", Command::DistractionFree),
            ("editor/fullscreen_mode", "ctrl-cmd-f", Command::FullScreen),
            ("editor/toggle_last_opened_bottom_panel", "cmd-j", Command::BottomPanel),
            ("editor/editor_2d", "ctrl-cmd-1", Command::ShowView),
            ("editor/editor_3d", "ctrl-cmd-2", Command::ShowView),
            ("editor/editor_script", "ctrl-cmd-3", Command::ShowScript),
            ("editor/editor_game", "ctrl-cmd-4", Command::ShowGame),
            ("editor/run_project", "cmd-b", Command::RunProject),
            ("editor/run_current_scene", "cmd-r", Command::RunScene),
            ("editor/pause_running_project", "ctrl-cmd-y", Command::DebugPause),
            ("editor/stop_running_project", "cmd-.", Command::StopRun),
            ("debugger/step_into", "f11", Command::DebugStepInto),
            ("debugger/step_over", "f10", Command::DebugStepOver),
            ("debugger/step_out", "alt-f11", Command::DebugStepOut),
            ("debugger/continue", "f12", Command::DebugContinue),
            ("editor/open_search", "cmd-f", Command::FilterNodes),
            ("scene_tree/add_child_node", "cmd-a", Command::AddNode),
            ("scene_tree/rename", "enter", Command::Rename),
            ("scene_tree/batch_rename", "shift-enter", Command::BatchRename),
            ("scene_tree/duplicate", "cmd-d", Command::Duplicate),
            ("scene_tree/delete", "delete", Command::Delete),
            ("scene_tree/copy_node_path", "cmd-shift-c", Command::CopyNodePath),
            ("editor/toggle_selected_nodes_visibility", "h", Command::ToggleVisibility),
            ("editor/lock_selected_nodes", "cmd-l", Command::LockNodes),
            ("editor/unlock_selected_nodes", "cmd-shift-l", Command::UnlockNodes),
            ("editor/group_selected_nodes", "cmd-g", Command::GroupNodes),
            ("editor/ungroup_selected_nodes", "cmd-shift-g", Command::UngroupNodes),
            ("spatial_editor/tool_move", "w", Command::Tool(Component::Position)),
            ("spatial_editor/tool_rotate", "e", Command::Tool(Component::Rotation)),
            ("spatial_editor/tool_scale", "r", Command::Tool(Component::Scale)),
            ("spatial_editor/local_coords", "t", Command::LocalSpace),
            ("spatial_editor/snap", "y", Command::Snap),
            ("spatial_editor/snap_to_floor", "pagedown", Command::SnapToFloor),
            ("canvas_item_editor/use_smart_snap", "shift-s", Command::SmartSnap),
            ("canvas_item_editor/use_grid_snap", "shift-g", Command::GridSnap),
            ("spatial_editor/view_grid", "#", Command::ShowGrid),
            ("spatial_editor/focus_aabb", "f", Command::Frame),
            ("spatial_editor/focus_origin", "o", Command::FrameOrigin),
            ("spatial_editor/1_viewport", "cmd-1", Command::Views(1)),
            ("spatial_editor/2_viewports", "cmd-2", Command::Views(2)),
            ("spatial_editor/4_viewports", "cmd-4", Command::Views(4)),
            ("animation_editor/play_animation", "d", Command::PlayAnimation),
            ("animation_editor/stop_animation", "s", Command::StopAnimation),
            ("script_editor/new_script", "cmd-n", Command::NewScriptFile),
            ("script_editor/close_file", "cmd-w", Command::CloseScript),
            ("script_editor/next_script", "cmd-shift-.", Command::NextScript),
            ("script_editor/prev_script", "cmd-shift-,", Command::PreviousScript),
            ("script_editor/history_previous", "alt-cmd-left", Command::GoBack),
            ("script_text_editor/find", "cmd-f", Command::FindInScript),
            ("script_text_editor/replace", "cmd-alt-f", Command::ReplaceInScript),
            ("script_text_editor/goto_line", "cmd-l", Command::GotoLine),
            ("script_text_editor/goto_function", "ctrl-cmd-j", Command::GotoFunction),
            ("script_text_editor/toggle_breakpoint", "cmd-shift-b", Command::ToggleBreakpoint),
            ("editor/find_in_files", "cmd-shift-f", Command::FindInFiles),
            ("editor/replace_in_files", "cmd-shift-r", Command::ReplaceInFiles),
        ];
        for (name, key, command) in shortcuts {
            assert!(command.shortcuts_on(true, KeymapId::Godot).contains(&key), "{name} is {key} in Godot, {command:?} here has {:?}", command.shortcuts_on(true, KeymapId::Godot));
            // Menus show the first one: Godot's.
            if command != Command::ShowView {
                assert_eq!(command.shortcuts_on(true, KeymapId::Godot)[0], key, "{name}");
            }
        }
    }

    #[test]
    fn outside_macos_no_two_commands_have_the_same_keys() {
        for keymap in KeymapId::ALL {
            let mut keys: HashMap<(&str, String), Command> = HashMap::new();
            for command in Command::all() {
                let places: &[&str] = match command.context() {
                    Some(context) if context.ends_with("&& scripts") => &["scripts"],
                    Some(context) if context.ends_with("!scripts") => &["scene"],
                    _ => &["scripts", "scene"],
                };
                for key in command.shortcuts_on(false, keymap) {
                    let key = crate::keys::elsewhere(key);
                    assert!(!gpui::Keystroke::parse_with_os(&key, gpui::OperatingSystem::Windows).unwrap().modifiers.platform, "{key} has no ⌘");
                    for place in places {
                        let other = keys.insert((place, key.to_string()), command);
                        assert!(other.is_none_or(|other| other == command), "{key} runs both {other:?} and {command:?} in {keymap:?}");
                    }
                }
            }
        }
    }

    /// The keys that Godot 4.8 lists on Windows, for the same commands as on macOS.
    #[test]
    fn outside_macos_the_keys_are_those_of_godot() {
        for (name, key, command) in [
            ("editor/save_scene", "ctrl-s", Command::Save),
            ("editor/save_scene_as", "ctrl-shift-s", Command::SaveAs),
            ("editor/save_all_scenes", "ctrl-alt-shift-s", Command::SaveAll),
            ("editor/quick_open", "alt-shift-o", Command::QuickOpen),
            ("editor/quick_open_scene", "ctrl-shift-o", Command::QuickOpenScene),
            ("editor/quick_open_script", "ctrl-alt-o", Command::QuickOpenScript),
            ("scene_tree/cut_node", "ctrl-x", Command::CutNodes),
            ("scene_tree/copy_node", "ctrl-c", Command::CopyNodes),
            ("scene_tree/paste_node", "ctrl-v", Command::PasteNodes),
            ("scene_tree/paste_node_as_sibling", "ctrl-shift-v", Command::PasteBeside),
            ("scene_tree/move_up", "ctrl-up", Command::MoveNodeUp),
            ("scene_tree/move_down", "ctrl-down", Command::MoveNodeDown),
            ("editor/open_scene", "ctrl-o", Command::OpenScene),
            ("editor/new_scene", "ctrl-n", Command::NewScene),
            ("editor/close_scene", "ctrl-shift-w", Command::CloseScene),
            ("editor/reopen_closed_scene", "ctrl-shift-t", Command::ReopenScene),
            ("editor/next_tab", "ctrl-tab", Command::NextScene),
            ("editor/prev_tab", "ctrl-shift-tab", Command::PreviousScene),
            ("ui_undo", "ctrl-z", Command::Undo),
            ("ui_redo", "ctrl-shift-z", Command::Redo),
            ("editor/file_quit", "ctrl-q", Command::Quit),
            ("editor/quit_to_project_list", "ctrl-shift-q", Command::OpenProject),
            ("editor/project_settings", "ctrl-shift-,", Command::ProjectSettings),
            ("editor/editor_settings", "ctrl-,", Command::Layouts),
            ("editor/command_palette", "ctrl-shift-p", Command::Search),
            ("editor/distraction_free_mode", "ctrl-shift-f11", Command::DistractionFree),
            ("editor/fullscreen_mode", "shift-f11", Command::FullScreen),
            ("editor/toggle_last_opened_bottom_panel", "ctrl-j", Command::BottomPanel),
            ("editor/editor_2d", "ctrl-f1", Command::ShowView),
            ("editor/editor_3d", "ctrl-f2", Command::ShowView),
            ("editor/editor_script", "ctrl-f3", Command::ShowScript),
            ("editor/editor_game", "ctrl-f4", Command::ShowGame),
            ("editor/run_project", "f5", Command::RunProject),
            ("editor/run_current_scene", "f6", Command::RunScene),
            ("editor/pause_running_project", "f7", Command::DebugPause),
            ("editor/stop_running_project", "f8", Command::StopRun),
            ("debugger/step_into", "f11", Command::DebugStepInto),
            ("debugger/step_over", "f10", Command::DebugStepOver),
            ("debugger/step_out", "alt-f11", Command::DebugStepOut),
            ("debugger/continue", "f12", Command::DebugContinue),
            ("editor/open_search", "ctrl-f", Command::FilterNodes),
            ("scene_tree/add_child_node", "ctrl-a", Command::AddNode),
            ("scene_tree/rename", "f2", Command::Rename),
            ("scene_tree/batch_rename", "shift-f2", Command::BatchRename),
            ("scene_tree/duplicate", "ctrl-d", Command::Duplicate),
            ("scene_tree/delete", "delete", Command::Delete),
            ("scene_tree/copy_node_path", "ctrl-shift-c", Command::CopyNodePath),
            ("editor/toggle_selected_nodes_visibility", "h", Command::ToggleVisibility),
            ("editor/lock_selected_nodes", "ctrl-l", Command::LockNodes),
            ("editor/unlock_selected_nodes", "ctrl-shift-l", Command::UnlockNodes),
            ("editor/group_selected_nodes", "ctrl-g", Command::GroupNodes),
            ("editor/ungroup_selected_nodes", "ctrl-shift-g", Command::UngroupNodes),
            ("spatial_editor/tool_move", "w", Command::Tool(Component::Position)),
            ("spatial_editor/tool_rotate", "e", Command::Tool(Component::Rotation)),
            ("spatial_editor/tool_scale", "r", Command::Tool(Component::Scale)),
            ("spatial_editor/local_coords", "t", Command::LocalSpace),
            ("spatial_editor/snap", "y", Command::Snap),
            ("spatial_editor/snap_to_floor", "pagedown", Command::SnapToFloor),
            ("canvas_item_editor/use_smart_snap", "shift-s", Command::SmartSnap),
            ("canvas_item_editor/use_grid_snap", "shift-g", Command::GridSnap),
            ("spatial_editor/view_grid", "#", Command::ShowGrid),
            ("spatial_editor/focus_aabb", "f", Command::Frame),
            ("spatial_editor/focus_origin", "o", Command::FrameOrigin),
            ("spatial_editor/1_viewport", "ctrl-1", Command::Views(1)),
            ("spatial_editor/2_viewports", "ctrl-2", Command::Views(2)),
            ("spatial_editor/4_viewports", "ctrl-4", Command::Views(4)),
            ("animation_editor/play_animation", "d", Command::PlayAnimation),
            ("animation_editor/stop_animation", "s", Command::StopAnimation),
            ("script_editor/new_script", "ctrl-n", Command::NewScriptFile),
            ("script_editor/close_file", "ctrl-w", Command::CloseScript),
            ("script_editor/next_script", "ctrl-shift-.", Command::NextScript),
            ("script_editor/prev_script", "ctrl-shift-,", Command::PreviousScript),
            ("script_editor/history_previous", "alt-left", Command::GoBack),
            ("script_text_editor/find", "ctrl-f", Command::FindInScript),
            ("script_text_editor/replace", "ctrl-r", Command::ReplaceInScript),
            ("script_text_editor/goto_line", "ctrl-g", Command::GotoLine),
            ("script_text_editor/goto_function", "ctrl-alt-f", Command::GotoFunction),
            ("script_text_editor/toggle_breakpoint", "f9", Command::ToggleBreakpoint),
            ("editor/find_in_files", "ctrl-shift-f", Command::FindInFiles),
            ("editor/replace_in_files", "ctrl-shift-r", Command::ReplaceInFiles),
        ] {
            let keys: Vec<_> = command.shortcuts_on(false, KeymapId::Godot).iter().map(|keys| crate::keys::elsewhere(keys)).collect();
            assert!(keys.iter().any(|keys| gpui::Keystroke::parse_with_os(keys, gpui::OperatingSystem::Windows).unwrap() == gpui::Keystroke::parse(key).unwrap()), "{name} is {key} in Godot, {command:?} here has {keys:?}");
        }
    }

    #[test]
    fn a_layout_moves_the_shortcuts_of_its_shifted_characters() {
        // Part of the French AZERTY table that macOS menus use.
        let french = KeyEquivalents(vec![('1', '&'), ('2', 'é'), ('4', '\''), ('/', ':'), ('#', '£')]);
        assert_eq!(french.apply("cmd-1"), "cmd-&");
        assert_eq!(french.apply("cmd-4"), "cmd-'");
        assert_eq!(french.apply("cmd-shift-/"), "cmd-shift-:");
        assert_eq!(french.apply("cmd-a"), "cmd-a", "letters keep their key");
        assert_eq!(french.apply("f3"), "f3");
        assert_eq!(french.apply("#"), "#", "typed as it is");
        assert_eq!(french.apply("cmd--"), "cmd--");
        assert_eq!(crate::keys::display_on(true, &french.apply("cmd-2")), "⌘É");
        for (count, key) in [(1, "cmd-&"), (2, "cmd-é"), (4, "cmd-'")] {
            let keys = Command::Views(count).shortcuts_on(true, KeymapId::Godot)[0];
            let binding = gpui::Keystroke::parse_with_os(&french.apply(keys), gpui::OperatingSystem::Mac).unwrap();
            assert_eq!(binding, gpui::Keystroke::parse(key).unwrap());
            assert_eq!(KeyEquivalents::default().apply(keys), keys);
        }
    }
}
