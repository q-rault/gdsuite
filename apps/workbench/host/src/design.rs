//! The styles: the shapes of the interface, apart from its colors and from
//! where the panels are. Corners, gaps, heights, and how a button, a tab or
//! an active tool is drawn.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleId {
    #[default]
    Workbench,
    Godot,
    Blender,
    /// Called « Épuré » at first.
    #[serde(alias = "minimal")]
    Linear,
}

impl StyleId {
    pub const ALL: [Self; 4] = [Self::Workbench, Self::Godot, Self::Blender, Self::Linear];

    pub fn label(self) -> &'static str {
        match self {
            Self::Workbench => "Workbench",
            Self::Godot => "Godot",
            Self::Blender => "Blender",
            Self::Linear => "Linear",
        }
    }

    /// The name used by `WORKBENCH_STYLE`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| format!("{id:?}").eq_ignore_ascii_case(name))
    }

    pub fn style(self) -> &'static Style {
        &STYLES[self as usize]
    }
}

/// The size of the text of the interface. The code has its own.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSize {
    Small,
    #[default]
    Normal,
    Large,
    Larger,
}

impl TextSize {
    pub const ALL: [Self; 4] = [Self::Small, Self::Normal, Self::Large, Self::Larger];

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "Petite",
            Self::Normal => "Normale",
            Self::Large => "Grande",
            Self::Larger => "Très grande",
        }
    }

    pub fn scale(self) -> f32 {
        [0.92, 1., 1.15, 1.3][self as usize]
    }
}

/// The room around the text: the height of rows and buttons, and the gaps.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    Compact,
    #[default]
    Normal,
    Airy,
}

impl Density {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Normal, Self::Airy];

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compacte",
            Self::Normal => "Normale",
            Self::Airy => "Aérée",
        }
    }

    pub fn scale(self) -> f32 {
        [0.88, 1., 1.18][self as usize]
    }
}

/// How the active tab of a row stands out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    /// A filled shape.
    Pill,
    /// The color of the panel under it, as a paper folder.
    Folder,
}

#[derive(Debug, PartialEq)]
pub struct Style {
    /// The corners of a field, of a button and of a panel.
    pub small: f32,
    pub medium: f32,
    pub panel: f32,
    /// Between two panels: also the handle that resizes them.
    pub gap: f32,
    /// The header of a panel, a button, then a field and its text.
    pub header: f32,
    pub button: f32,
    pub field: (f32, f32),
    /// A button has a line around it.
    pub outline: bool,
    /// A button has no background until the pointer is over it.
    pub flat: bool,
    /// An active tool has the accent color, not a tint of it.
    pub solid: bool,
    /// A panel has a line around it.
    pub card: bool,
    /// The tree and the files are on the window itself, without a panel.
    pub flush: bool,
    pub tab: Tab,
    /// The family of the text, or the one of macOS, and its size.
    pub font: Option<&'static str>,
    pub text: f32,
}

const STYLES: [Style; 4] = [
    Style { small: 4., medium: 6., panel: 6., gap: 4., header: 32., button: 28., field: (20., 11.), outline: false, flat: false, solid: false, card: false, flush: false, tab: Tab::Pill, font: None, text: 13. },
    // The corner radius and the sizes of Godot 4.8.
    Style { small: 4., medium: 4., panel: 4., gap: crate::godot::GAP, header: 32., button: 28., field: (28., 14.), outline: false, flat: false, solid: false, card: false, flush: false, tab: Tab::Folder, font: Some(crate::godot::FONT), text: 13. },
    // `userdef_default_theme.c`: a roundness of 0.2 for buttons and 0.4 for
    // panels, for a widget 20 points high; a line around each button.
    Style { small: 4., medium: 4., panel: 8., gap: 2., header: 28., button: 22., field: (20., 11.), outline: true, flat: false, solid: true, card: false, flush: false, tab: Tab::Folder, font: Some(crate::godot::FONT), text: 12. },
    // The radii 4, 6 and 8 of linear.app's style sheets.
    Style { small: 4., medium: 6., panel: 8., gap: 8., header: 36., button: 28., field: (24., 13.), outline: false, flat: true, solid: false, card: true, flush: true, tab: Tab::Pill, font: Some(crate::godot::FONT), text: 13. },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_is_its_own_and_keeps_a_handle_to_resize_the_panels() {
        for (index, id) in StyleId::ALL.into_iter().enumerate() {
            assert_eq!(StyleId::parse(&format!("{id:?}")), Some(id));
            assert!(id.style().gap >= 2. && id.style().button >= 20.);
            assert!(StyleId::ALL[index + 1..].iter().all(|other| other.style() != id.style()));
        }
    }
}
