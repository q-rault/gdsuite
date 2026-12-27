//! Menus in the panel headers, as in Blender: the 3D view has Vue, Ajouter
//! and Objet, the scene tree has Nœud. Their entries come from the command
//! list. A menu opens as a strip under the header rather than a dropdown,
//! since the 3D view is a native layer that would hide a dropdown.

use crate::commands::Command;
use crate::layout::Panel;
use crate::transform::Component;
use crate::views::ViewAxis;
use crate::workspaces::{Hidden, header_hint, hit_box};
use crate::{Workbench, theme};
use gpui::{Context, Div, MouseButton, SharedString, Stateful, div, prelude::*, px, rgb};

/// The menu of the active view, named after how it looks at the scene.
const VIEW: (&str, &[Command]) = ("Perspective", &[Command::View(ViewAxis::Top), Command::View(ViewAxis::Bottom), Command::View(ViewAxis::Left), Command::View(ViewAxis::Right), Command::View(ViewAxis::Front), Command::View(ViewAxis::Rear), Command::View(ViewAxis::Perspective), Command::View(ViewAxis::Orthogonal), Command::FrameOrigin]);

type Menus = &'static [(&'static str, &'static [Command])];

pub fn menus(panel: Panel) -> Menus {
    match panel {
        // The two menus of Godot's 3D toolbar.
        Panel::Viewport if theme::godot() => &[
            ("Transformation", &[Command::Modal(Component::Position), Command::Modal(Component::Rotation), Command::Modal(Component::Scale), Command::Snap, Command::SmartSnap, Command::GridSnap, Command::SnapSettings, Command::SnapToFloor, Command::LockNodes, Command::UnlockNodes, Command::GroupNodes, Command::UngroupNodes]),
            ("Affichage", &[Command::Views(1), Command::Views(2), Command::Views(4), Command::ShowOrigin, Command::ShowGrid, Command::PreviewSun, Command::PreviewEnvironment, Command::DaylightSettings, Command::Frame]),
            VIEW,
        ],
        Panel::Viewport => &[
            (
                "Vue",
                &[
                    Command::Frame,
                    Command::Views(1),
                    Command::Views(2),
                    Command::Views(4),
                    Command::ShowOrigin,
                    Command::ShowGrid,
                    Command::PreviewSun,
                    Command::PreviewEnvironment,
                    Command::DaylightSettings,
                    Command::Tool(Component::Position),
                    Command::Tool(Component::Rotation),
                    Command::Tool(Component::Scale),
                ],
            ),
            ("Ajouter", &[Command::AddNode]),
            (
                "Objet",
                &[
                    Command::Modal(Component::Position),
                    Command::Modal(Component::Rotation),
                    Command::Modal(Component::Scale),
                    Command::Snap,
                    Command::SmartSnap,
                    Command::GridSnap,
                    Command::SnapSettings,
                    Command::SnapToFloor,
                    Command::Duplicate,
                    Command::Rename,
                    Command::Delete,
                    Command::LockNodes,
                    Command::UnlockNodes,
                    Command::GroupNodes,
                    Command::UngroupNodes,
                ],
            ),
            VIEW,
        ],
        Panel::Scene => &[(
            "Nœud",
            &[Command::AddNode, Command::CutNodes, Command::CopyNodes, Command::PasteNodes, Command::PasteBeside, Command::Duplicate, Command::MoveNodeUp, Command::MoveNodeDown, Command::Rename, Command::Delete, Command::Frame, Command::OpenScript, Command::AttachScript],
        )],
        Panel::Script => &[("Script", &[Command::SaveScript, Command::FormatScript, Command::FindInScript, Command::ReplaceInScript, Command::FindInFiles, Command::GotoLine, Command::GotoFunction, Command::GotoDefinition, Command::GoBack, Command::NextScript, Command::PreviousScript, Command::CloseScript, Command::ToggleBreakpoint, Command::OpenScript, Command::AttachScript])],
        Panel::Shader => &[("Shader", &[Command::NewShaderFile, Command::SaveScript, Command::FindInScript, Command::ReplaceInScript, Command::FindInFiles, Command::GotoLine, Command::NextScript, Command::PreviousScript, Command::CloseScript])],
        Panel::Files | Panel::Inspector | Panel::Output | Panel::Animation | Panel::Project | Panel::Import | Panel::Debugger | Panel::Export | Panel::Search | Panel::TileSet | Panel::SpriteFrames | Panel::Compare | Panel::Nodes | Panel::Audio | Panel::Groups | Panel::History => &[],
    }
}

impl Workbench {
    /// The menu names of a panel header.
    /// `tight`: one icon in place of the only name. `hidden` goes in its tooltip.
    pub(super) fn header_menu_buttons(&self, panel: Panel, tight: bool, hidden: Option<Hidden>, cx: &mut Context<Self>) -> Option<Div> {
        let menus = menus(panel);
        if menus.is_empty() || (panel == Panel::Viewport && self.canvas_scene()) {
            return None;
        }
        let verify = self.verify.is_some();
        Some(theme::tool_group().children(menus.iter().enumerate().map(|(index, (name, _))| {
            let open = self.header_menu == Some((panel, index));
            let shown = if panel == Panel::Viewport && *name == VIEW.0 { self.view_axis().name() } else { name };
            let entity = cx.entity();
            let point = format!("header:{panel:?}:{name}");
            let tight = tight && menus.len() == 1;
            let text = if tight { "" } else { shown };
            let hidden = hidden.clone();
            let label = *name;
            if open { theme::control(text, true) } else { theme::quiet(text) }
                // Two panels with the same id would close each other's tooltip.
                .id(SharedString::from(format!("header-menu-{panel:?}-{index}")))
                .px(px(if tight { 0. } else { 6. }))
                .when(tight, |menu| menu.child(theme::icon("GuiTabMenuHl", theme::get().text)).tooltip(move |_, cx| theme::tooltip(cx, header_hint(None, hidden.as_ref(), label))))
                .text_size(theme::text(if theme::godot_style() { 14. } else { 11. }))
                .when(theme::godot_style(), |name| name.text_color(gpui::rgb(theme::get().text)))
                .relative()
                .children(verify.then(|| {
                    hit_box(move |hitbox, cx| {
                        entity.update(cx, |this, _| {
                            let at = this.test.mark(point.clone(), hitbox);
                            this.test.points.insert(point.clone(), at);
                        });
                    })
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.header_menu = if open { None } else { Some((panel, index)) };
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        })))
    }

    /// The entries of the open menu, under the header of its panel.
    pub(super) fn header_menu_strip(&self, panel: Panel, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (open, index) = self.header_menu?;
        if open != panel || (panel == Panel::Viewport && self.canvas_scene()) {
            return None;
        }
        let (_, commands) = menus(panel).get(index)?;
        let palette = theme::get();
        let verify = self.verify.is_some();
        Some(
            div()
                .id("header-menu")
                // In a low panel it scrolls, and leaves the rows under it out.
                .flex_initial()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .gap_1()
                .px_2()
                .py_1()
                .bg(rgb(palette.chrome))
                .border_b_1()
                .border_color(rgb(palette.border))
                .children(commands.iter().map(|&command| {
                    let enabled = self.can_run(command);
                    let label = command.label();
                    let entity = cx.entity();
                    let point = format!("header-entry:{label}");
                    let checked = self.menu_state.as_ref().is_some_and(|state| state.checks(command));
                    theme::action("", enabled)
                        .when(checked, |entry| entry.child(theme::icon("ImportCheck", palette.accent_text).size(px(12.))))
                        .child(label)
                        .px_2()
                        .gap_2()
                        .text_size(theme::text(11.))
                        .relative()
                        .children(self.shortcut_text(command).map(|shortcut| {
                            div().text_color(rgb(palette.muted)).child(shortcut)
                        }))
                        .children(verify.then(|| {
                            hit_box(move |hitbox, cx| {
                                entity.update(cx, |this, _| {
                                    let at = this.test.mark(point.clone(), hitbox);
                                    this.test.points.insert(point.clone(), at);
                                });
                            })
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if !enabled {
                                    return;
                                }
                                this.header_menu = None;
                                this.run_command(command, window, cx);
                            }),
                        )
                })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_menus_hold_listed_commands_once() {
        for panel in Panel::ALL {
            for (name, commands) in menus(panel) {
                assert!(!commands.is_empty(), "{name} is empty");
                for command in *commands {
                    assert!(Command::all().any(|listed| listed == *command), "{command:?} is not in the command list");
                    assert_eq!(commands.iter().filter(|other| *other == command).count(), 1);
                }
            }
        }
        assert_eq!(menus(Panel::Viewport).len(), 4);
    }
}
