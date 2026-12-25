//! The colors of the interface, as data. Each set fills the same roles, dark
//! and light, and the code asks for a role, never a color.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorsId {
    #[default]
    Workbench,
    Godot,
    Blender,
    Linear,
    Catppuccin,
    /// Made by the user, in `own_colors.rs`.
    Own,
}

/// Dark, light, or as macOS is.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Dark,
    Light,
    System,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::System];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Sombre",
            Self::Light => "Clair",
            Self::System => "Comme macOS",
        }
    }
}

impl ColorsId {
    pub const ALL: [Self; 6] = [Self::Workbench, Self::Godot, Self::Blender, Self::Linear, Self::Catppuccin, Self::Own];

    pub fn label(self) -> &'static str {
        match self {
            Self::Workbench => "Workbench",
            Self::Godot => "Godot",
            Self::Blender => "Blender",
            Self::Linear => "Linear",
            Self::Catppuccin => "Catppuccin",
            Self::Own => "Les miennes",
        }
    }

    /// The name used by `WORKBENCH_THEME`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| format!("{id:?}").eq_ignore_ascii_case(name))
    }

    pub fn palette(self, dark: bool) -> &'static Palette {
        if self == Self::Own {
            return crate::theme::own().palette(dark);
        }
        &PALETTES[self as usize][usize::from(!dark)]
    }
}

/// The color of each role, as 0xRRGGBB.
#[derive(Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Behind the panels, and the gaps between them.
    pub window: u32,
    /// The bars at the top and bottom of the window.
    pub bar: u32,
    /// The header of a panel, and dialogs.
    pub chrome: u32,
    pub panel: u32,
    /// Text fields, lists and tooltips.
    pub field: u32,
    /// Behind the text of a file.
    pub code: u32,
    pub border: u32,
    pub divider: u32,
    pub control: u32,
    pub hover: u32,
    pub selected: u32,
    /// The selected row of a tree.
    pub row: u32,
    pub text: u32,
    pub muted: u32,
    pub disabled: u32,
    pub accent: u32,
    pub accent_hover: u32,
    /// Text on an accent background.
    pub accent_ink: u32,
    /// Text of an active control.
    pub accent_text: u32,
    pub warning: u32,
    pub error: u32,
    /// The X, Y and Z fields, and the R, G and B tracks.
    pub axes: [u32; 3],
}

impl Palette {
    /// White on a dark set, black on a light one.
    pub fn ink(&self) -> u32 {
        if self.dark { 0xffffff } else { 0x000000 }
    }

    /// The panel with some ink over it, as Godot makes the lines of its trees.
    pub fn over_panel(&self, share: f32) -> u32 {
        mix(self.panel, self.ink(), share)
    }

    /// An RGBA color over the background of a file, without transparency.
    pub fn solid(&self, color: u32) -> u32 {
        mix(self.code, color >> 8, (color & 0xff) as f32 / 255.) << 8 | 0xff
    }
}

/// From 1 to 21, as WCAG measures it.
pub fn contrast(one: u32, other: u32) -> f32 {
    let light = |color: u32| {
        let channel = |shift: u32| {
            let value = (color >> shift & 0xff) as f32 / 255.;
            if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0) + 0.05
    };
    let (one, other) = (light(one), light(other));
    one.max(other) / one.min(other)
}

pub fn mix(from: u32, to: u32, share: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |color, shift| {
        let channel = |color: u32| (color >> shift & 0xff) as f32;
        color << 8 | (channel(from) + (channel(to) - channel(from)) * share).round() as u32
    })
}

const PALETTES: [[Palette; 2]; 5] = [
    [
        Palette {
            dark: true,
            window: 0x17181a,
            bar: 0x202124,
            chrome: 0x202124,
            panel: 0x252629,
            field: 0x1b1c1e,
            code: 0x1b1c1e,
            border: 0x373a40,
            divider: 0x191a1c,
            control: 0x2d3035,
            hover: 0x383c44,
            selected: 0x263953,
            row: 0x454850,
            text: 0xf0f1f3,
            muted: 0xb5bac4,
            disabled: 0x868c97,
            accent: 0x569eff,
            accent_hover: 0x81b7ff,
            accent_ink: 0x101a2b,
            accent_text: 0xb6d5ff,
            warning: 0xf4be72,
            error: 0xf5969c,
            axes: [0xf08b91, 0x99cc83, 0x8dbbf7],
        },
        Palette {
            dark: false,
            window: 0xd3d6dc,
            bar: 0xe9ebef,
            chrome: 0xe9ebef,
            panel: 0xf6f7f9,
            field: 0xffffff,
            code: 0xffffff,
            border: 0xc8ccd3,
            divider: 0xd3d6dc,
            control: 0xe2e5ea,
            hover: 0xd5d9e0,
            selected: 0xcddffa,
            row: 0xcddffa,
            text: 0x1d1f23,
            muted: 0x4c525d,
            disabled: 0x6f7580,
            accent: 0x1f69e0,
            accent_hover: 0x1a5ac2,
            accent_ink: 0xffffff,
            accent_text: 0x134a9c,
            warning: 0x855000,
            error: 0xb3261e,
            axes: [0xc0333d, 0x3b7d22, 0x2463c4],
        },
    ],
    [
        // Godot 4.8's default editor theme (Modern style, Default preset), read
        // from the running editor. Godot draws text in white with some
        // transparency; the colors below are that white over its panels.
        Palette {
            dark: true,
            window: 0x141414,
            bar: 0x141414,
            chrome: 0x141414,
            panel: 0x292929,
            field: 0x1c1c1c,
            code: 0x1a1a1a,
            border: 0x363636,
            divider: 0x141414,
            control: 0x424242,
            hover: 0x4d4d4d,
            selected: 0x464646,
            row: 0x4a4a4a,
            text: 0xc9c9c9,
            muted: 0x959595,
            disabled: 0x747474,
            accent: 0x569eff,
            accent_hover: 0x81b7ff,
            accent_ink: 0x101a2b,
            accent_text: 0x6aa9ff,
            warning: 0xd4c79e,
            error: 0xff786b,
            axes: [0xe06178, 0xc2ed66, 0x6babf5],
        },
        // Its Light preset, computed as `theme_modern.cpp` does from the base
        // color e6e6e6 and the contrast -0.06. The dimmest text is darker here.
        Palette {
            dark: false,
            window: 0xfdfdfd,
            bar: 0xfdfdfd,
            chrome: 0xfdfdfd,
            panel: 0xe6e6e6,
            field: 0xf5f5f5,
            code: 0xffffff,
            border: 0xd1d1d1,
            divider: 0xfdfdfd,
            control: 0xcacaca,
            hover: 0xbebebe,
            selected: 0xc5c5c5,
            row: 0xc3c3c3,
            text: 0x3a3a3a,
            muted: 0x525252,
            disabled: 0x757575,
            accent: 0x2e80ff,
            accent_hover: 0x1766e0,
            accent_ink: 0x0a1a33,
            accent_text: 0x0b479f,
            warning: 0x7a5200,
            error: 0xb3261e,
            axes: [0xbf2f4a, 0x4b7300, 0x1f66b8],
        },
    ],
    [
        // `userdef_default_theme.c`: header and properties 303030, buttons
        // 545454, text fields 1d1d1d, selection 4772b3.
        Palette {
            dark: true,
            window: 0x181818,
            bar: 0x181818,
            chrome: 0x303030,
            panel: 0x303030,
            field: 0x1d1d1d,
            code: 0x232323,
            border: 0x3d3d3d,
            divider: 0x181818,
            control: 0x545454,
            hover: 0x656565,
            selected: 0x334d80,
            row: 0x334d80,
            text: 0xe6e6e6,
            muted: 0xc3c3c3,
            disabled: 0x8c8c8c,
            accent: 0x4772b3,
            accent_hover: 0x5680c2,
            accent_ink: 0xffffff,
            accent_text: 0xb7d2ff,
            warning: 0xffaf29,
            error: 0xff8a78,
            axes: [0xff5c74, 0x8bdc00, 0x5aa9ff],
        },
        // `Blender_Light.xml`: panels cccccc on b3b3b3, buttons dbdbdb. Its
        // text fields are dark with light text; here they are light.
        Palette {
            dark: false,
            window: 0x8f8f8f,
            bar: 0xb3b3b3,
            chrome: 0xb3b3b3,
            panel: 0xcccccc,
            field: 0xe6e6e6,
            code: 0xe6e6e6,
            border: 0x999999,
            divider: 0x8f8f8f,
            control: 0xdbdbdb,
            hover: 0xebebeb,
            selected: 0xa9c0e6,
            row: 0xa9c0e6,
            text: 0x1a1a1a,
            muted: 0x333333,
            disabled: 0x575757,
            accent: 0x4772b3,
            accent_hover: 0x3a619b,
            accent_ink: 0xffffff,
            accent_text: 0x173a70,
            warning: 0x6b3d00,
            error: 0x96160e,
            axes: [0xa81d34, 0x2f5a00, 0x1a4f96],
        },
    ],
    [
        // The variables of linear.app's own style sheets: four levels of near
        // black, thin lines, gray selections, and violet only for the main action.
        Palette {
            dark: true,
            window: 0x08090a,
            bar: 0x08090a,
            chrome: 0x0f1011,
            panel: 0x0f1011,
            field: 0x191a1b,
            code: 0x0f1011,
            border: 0x23252a,
            divider: 0x08090a,
            control: 0x1c1c1f,
            hover: 0x28282c,
            selected: 0x2e2e33,
            row: 0x28282c,
            text: 0xf7f8f8,
            muted: 0x8a8f98,
            disabled: 0x6b6f77,
            accent: 0x5e6ad2,
            accent_hover: 0x828fff,
            accent_ink: 0xffffff,
            accent_text: 0xf7f8f8,
            warning: 0xf0bf00,
            error: 0xeb5757,
            axes: [0xeb5757, 0x4cb782, 0x4ea7fc],
        },
        Palette {
            dark: false,
            window: 0xf0f0f0,
            bar: 0xf8f8f8,
            chrome: 0xffffff,
            panel: 0xffffff,
            field: 0xf8f8f8,
            code: 0xffffff,
            border: 0xe4e2e4,
            divider: 0xf0f0f0,
            control: 0xf4f2f4,
            hover: 0xe9e8ea,
            selected: 0xe4e2e8,
            row: 0xeeedef,
            text: 0x282a30,
            muted: 0x5f5e67,
            disabled: 0x86848d,
            accent: 0x5e6ad2,
            accent_hover: 0x7070ff,
            accent_ink: 0xffffff,
            accent_text: 0x282a30,
            warning: 0x855600,
            error: 0xb42332,
            axes: [0xc23a48, 0x2d7d3a, 0x3f5fd0],
        },
    ],
    [
        // Catppuccin Mocha and Latte (MIT license), with a darker text where
        // Latte's is too pale to read at this size.
        Palette {
            dark: true,
            window: 0x11111b,
            bar: 0x181825,
            chrome: 0x181825,
            panel: 0x1e1e2e,
            field: 0x181825,
            code: 0x1e1e2e,
            border: 0x313244,
            divider: 0x11111b,
            control: 0x313244,
            hover: 0x45475a,
            selected: 0x3d3a5c,
            row: 0x45475a,
            text: 0xcdd6f4,
            muted: 0xa6adc8,
            disabled: 0x7f849c,
            accent: 0xcba6f7,
            accent_hover: 0xb4befe,
            accent_ink: 0x11111b,
            accent_text: 0xd9c2fa,
            warning: 0xf9e2af,
            error: 0xf38ba8,
            axes: [0xf38ba8, 0xa6e3a1, 0x89b4fa],
        },
        Palette {
            dark: false,
            window: 0xccd0da,
            bar: 0xe6e9ef,
            chrome: 0xe6e9ef,
            panel: 0xeff1f5,
            field: 0xfafbfc,
            code: 0xeff1f5,
            border: 0xbcc0cc,
            divider: 0xccd0da,
            control: 0xdce0e8,
            hover: 0xccd0da,
            selected: 0xdccff5,
            row: 0xdccff5,
            text: 0x3c3f56,
            muted: 0x505369,
            disabled: 0x6c6f85,
            accent: 0x8839ef,
            accent_hover: 0x7028d0,
            accent_ink: 0xffffff,
            accent_text: 0x5b1fae,
            warning: 0x855000,
            error: 0xb80d33,
            axes: [0xb80d33, 0x2f7a1f, 0x1e58d8],
        },
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_godot_colors_are_those_read_from_godot() {
        let godot = ColorsId::Godot.palette(true);
        // interface/theme/base_color, the editor background and Button.normal in Godot 4.8.
        assert_eq!([godot.panel, godot.window, godot.control], [0x292929, 0x141414, 0x424242]);
        assert_eq!(godot.accent, 0x569eff);
        // The lines of its trees, the header of a class and the row under the pointer.
        assert_eq!([0.2, 0.1, 0.075, 0.042].map(|share| godot.over_panel(share)), [0x545454, 0x3e3e3e, 0x393939, 0x323232]);
        assert_eq!([godot.solid(0xff7085ff), godot.solid(0x12345600)], [0xff7085ff, godot.code << 8 | 0xff]);
        assert_eq!(ColorsId::parse("blender"), Some(ColorsId::Blender));
        assert_eq!(ColorsId::parse("other"), None);
    }

    /// Every set can be read, dark and light: 4.5 for text, 3 for what is dimmed.
    #[test]
    fn the_text_of_every_set_can_be_read() {
        let mut wrong = Vec::new();
        let mut sets: Vec<_> = ColorsId::ALL.into_iter().map(|id| (id == ColorsId::Godot, format!("{id:?}"), [id.palette(true), id.palette(false)])).collect();
        // Whatever the user chooses: 27 accents on 27 grounds.
        let colors: Vec<u32> = (0..27u32).map(|index| [1, 3, 9].into_iter().fold(0, |color, place| color << 8 | [0x00, 0x80, 0xff][(index / place % 3) as usize])).collect();
        for &accent in &colors {
            for &ground in &colors {
                let own = crate::own_colors::Own { accent, dark: ground, light: ground };
                sets.push((false, format!("{accent:06x} on {ground:06x}"), [own.palette(true), own.palette(false)]));
            }
        }
        for (godot, id, palettes) in sets {
            for (dark, p) in [true, false].into_iter().zip(palettes) {
                assert_eq!(p.dark, dark);
                assert_ne!(p.control, p.hover);
                let mut check = |name: &str, ink: u32, under: u32, least: f32| {
                    let found = contrast(ink, under);
                    if found < least {
                        wrong.push(format!("{id} dark {dark}: {name} {ink:06x} on {under:06x} is {found:.2}, not {least}"));
                    }
                };
                for (place, under) in [("panel", p.panel), ("bar", p.bar), ("chrome", p.chrome), ("field", p.field), ("control", p.control), ("row", p.row)] {
                    check(&format!("text on {place}"), p.text, under, 4.5);
                }
                for (place, under) in [("panel", p.panel), ("chrome", p.chrome), ("field", p.field)] {
                    check(&format!("muted on {place}"), p.muted, under, 4.5);
                    check(&format!("disabled on {place}"), p.disabled, under, 3.);
                }
                check("active control", p.accent_text, p.selected, if godot { 3.5 } else { 4.5 });
                check("accent", p.accent_ink, p.accent, 4.5);
                check("warning", p.warning, p.panel, 4.5);
                check("error", p.error, p.panel, 4.5);
                p.axes.iter().for_each(|&axis| check("axis", axis, p.field, 3.));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
