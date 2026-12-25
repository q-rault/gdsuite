//! The menu opened by a right click, made of entries from the command list.
//! It stays inside the panel that opened it: the 3D view is a native layer
//! above the window's own elements, so a menu crossing it would be cut.

use crate::commands::Command;
use crate::layout::Panel;
use crate::{Workbench, theme, workspaces::hit_point};
use gpui::{Bounds, Context, MouseButton, Pixels, Point, div, point, prelude::*, px, rgb};

/// The menu of a node in the scene tree. `None` marks a separator.
pub const TREE: &[Option<Command>] = &[
    Some(Command::AddNode),
    None,
    Some(Command::Duplicate),
    Some(Command::Rename),
    Some(Command::BatchRename),
    Some(Command::Delete),
    None,
    Some(Command::ChangeType),
    Some(Command::MakeRoot),
    Some(Command::SaveBranch),
    Some(Command::UniqueName),
    Some(Command::ShowInFiles),
    None,
    Some(Command::LockNodes),
    Some(Command::UnlockNodes),
    Some(Command::GroupNodes),
    Some(Command::UngroupNodes),
    None,
    Some(Command::Frame),
    Some(Command::OpenScript),
    Some(Command::AttachScript),
];

/// The menu of a file, or of the folder shown, in Fichiers.
pub const FILES: &[Option<Command>] = &[
    Some(Command::NewFolder),
    Some(Command::NewSceneFile),
    Some(Command::NewScriptFile),
    Some(Command::NewShaderFile),
    None,
    Some(Command::OpenAsText),
    Some(Command::ImportSettings),
    None,
    Some(Command::AddFavorite),
    Some(Command::RemoveFavorite),
    None,
    Some(Command::RenameFile),
    Some(Command::DeleteFile),
];

const WIDTH: f32 = 210.;
const ROW: f32 = 24.;
const SEPARATOR: f32 = 9.;
const PADDING: f32 = 4.;

pub struct ContextMenu {
    /// Where the pointer was, in window coordinates.
    pub position: Point<Pixels>,
    pub entries: &'static [Option<Command>],
    /// The panel that draws it.
    pub panel: Panel,
}

fn height(entries: &[Option<Command>]) -> f32 {
    2. * PADDING + entries.iter().map(|entry| if entry.is_some() { theme::scaled(ROW) } else { SEPARATOR }).sum::<f32>()
}

/// The menu's start along one axis, from the pane's start: at the pointer,
/// moved back so that it ends inside the pane, and never before its start.
fn clamp(pointer: f32, start: f32, length: f32, size: f32) -> f32 {
    (pointer - start).min(length - size).max(0.)
}

impl Workbench {
    /// A right click on a node keeps the selection if the node is in it, as in
    /// Godot, and otherwise selects that node alone.
    pub(super) fn open_tree_menu(&mut self, path: &str, position: Point<Pixels>) {
        if !self.selected_paths.iter().any(|selected| selected == path) {
            self.select(path, false);
        }
        self.context_menu = Some(ContextMenu { position, entries: TREE, panel: Panel::Scene });
    }

    pub(super) fn can_run(&self, command: Command) -> bool {
        match command {
            Command::Rename => self.can_rename(),
            Command::BatchRename => self.can_rename_all(),
            Command::ChangeType => self.can_change_type(),
            Command::MakeRoot | Command::SaveBranch => self.can_detach(),
            Command::UniqueName => self.can_be_unique(),
            Command::ShowInFiles => self.instance_file().is_some(),
            Command::PasteNodes | Command::PasteBeside => self.clipboard.is_some(),
            Command::CutNodes | Command::CopyNodes | Command::MoveNodeUp | Command::MoveNodeDown | Command::Duplicate | Command::Delete | Command::Frame | Command::Modal(_) => {
                !self.selected_paths.is_empty()
            }
            Command::LockNodes | Command::UnlockNodes | Command::GroupNodes | Command::UngroupNodes => Self::mark_command(command).is_some_and(|(mark, on)| self.can_mark(mark, on)),
            Command::AddFavorite => self.files.chosen().iter().any(|file| !self.files.is_favorite(file)),
            Command::RemoveFavorite => self.files.chosen().iter().any(|file| self.files.is_favorite(file)),
            Command::RenameFile | Command::DeleteFile | Command::ImportSettings => self.selected_file().is_some(),
            // The others open as text with a double click.
            Command::OpenAsText => self.files.selected.as_deref().is_some_and(|name| name.ends_with(".tscn") || name.ends_with(".tres")),
            Command::View(_) | Command::FrameOrigin => self.can_turn_view(),
            Command::ShowOrigin | Command::Snap => !self.canvas_scene(),
            Command::SnapToFloor => !self.canvas_scene() && !self.selected_paths.is_empty(),
            Command::SmartSnap | Command::GridSnap => self.canvas_scene(),
            Command::AddNode => !self.nodes.is_empty(),
            Command::OpenScript => self.can_open_node_script(),
            Command::AttachScript => self.can_attach_script(),
            Command::SaveScript => self.script.open.as_ref().is_some_and(|open| open.buffer.dirty()),
            Command::NextScript | Command::PreviousScript => self.script.scripts().count() > 1,
            Command::FormatScript
            | Command::FindInScript
            | Command::ReplaceInScript
            | Command::GotoLine
            | Command::GotoFunction
            | Command::GotoDefinition
            | Command::GoBack
            | Command::CloseScript
            | Command::ToggleBreakpoint => self.script.open.is_some(),
            _ => self.debugger.can_run(command),
        }
    }

    /// The open menu, placed inside `pane`, the bounds of the panel drawing it.
    pub(super) fn context_menu_view(&self, panel: Panel, pane: Bounds<Pixels>, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let menu = self.context_menu.as_ref().filter(|menu| menu.panel == panel)?;
        let palette = theme::get();
        // Godot shows only the one that would change something.
        let useful = |command: Command| !matches!(command, Command::AddFavorite | Command::RemoveFavorite | Command::OpenAsText | Command::BatchRename | Command::ShowInFiles | Command::LockNodes | Command::UnlockNodes | Command::GroupNodes | Command::UngroupNodes) || self.can_run(command);
        let mut entries: Vec<Option<Command>> = menu.entries.iter().copied().filter(|entry| entry.is_none_or(useful)).collect();
        entries.dedup_by(|next, last| next.is_none() && last.is_none());
        let origin = point(
            px(clamp(f32::from(menu.position.x), f32::from(pane.origin.x), f32::from(pane.size.width), theme::wide(WIDTH))),
            px(clamp(
                f32::from(menu.position.y),
                f32::from(pane.origin.y),
                f32::from(pane.size.height),
                height(&entries),
            )),
        );
        let verify = self.verify.is_some();
        Some(
            div()
                .id("context-menu")
                .absolute()
                .max_h(pane.size.height)
                .overflow_y_scroll()
                .left(origin.x)
                .top(origin.y)
                .w(px(theme::wide(WIDTH)))
                .py(px(PADDING))
                .flex()
                .flex_col()
                .occlude()
                .bg(rgb(palette.field))
                .border_1()
                .border_color(rgb(palette.border))
                .rounded(crate::theme::medium())
                .shadow_md()
                .text_size(theme::text(12.))
                .children(entries.into_iter().map(|entry| {
                    let Some(command) = entry else {
                        return div()
                            .flex_none()
                            .h(px(SEPARATOR))
                            .flex()
                            .items_center()
                            .child(div().w_full().h(px(1.)).bg(rgb(palette.border)));
                    };
                    let enabled = self.can_run(command);
                    let label = command.label();
                    let shortcut = self.shortcut_text(command);
                    let entity = cx.entity();
                    let name = format!("menu:{label}");
                    div()
                        .flex_none()
                        .h(theme::tall(ROW))
                        .mx(px(PADDING))
                        .px_2()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_between()
                        .rounded(crate::theme::small())
                        .text_color(rgb(if enabled { palette.text } else { palette.disabled }))
                        .when(enabled, |row| {
                            row.cursor_pointer().hover(|style| {
                                style.bg(rgb(palette.accent)).text_color(rgb(palette.accent_ink))
                            })
                        })
                        .child(label)
                        .children(shortcut.map(|shortcut| div().text_size(theme::text(11.)).opacity(0.7).child(shortcut)))
                        .children(verify.then(|| {
                            hit_point(move |point, cx| {
                                entity.update(cx, |this, _| {
                                    this.test.points.insert(name.clone(), point);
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
                                this.context_menu = None;
                                this.run_command(command, window, cx);
                            }),
                        )
                })),
        )
    }
}

pub(crate) fn test_right_click(position: Point<Pixels>, window: &mut gpui::Window, cx: &mut gpui::App) {
    for input in [
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            button: MouseButton::Right,
            position,
            click_count: 1,
            ..Default::default()
        }),
        gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
            button: MouseButton::Right,
            position,
            click_count: 1,
            ..Default::default()
        }),
    ] {
        window.dispatch_event(input, cx);
    }
}

/// Right-clicks the test row, closes the menu with Escape, opens it again,
/// then clicks `label`. The selection must not change on the way.
pub(super) fn verify_tree_menu(
    label: &str,
    entity: &gpui::WeakEntity<Workbench>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    let (row, selection) = entity
        .update(cx, |this, _| {
            let row = this.test.scene_row.expect("test tree row was not drawn");
            assert!(this.scene_pane.contains(&row));
            (row, this.selected_paths.clone())
        })
        .expect("test window was closed");
    test_right_click(row, window, cx);
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, _| {
            assert!(this.context_menu.is_some(), "a right click on a row opens its menu");
            assert_eq!(this.selected_paths, selection, "a right click in the selection keeps it");
        })
        .unwrap();
    crate::test_key("escape", window, cx);
    entity
        .update(cx, |this, _| {
            assert!(this.context_menu.is_none(), "Escape closes the menu");
            assert_eq!(this.selected_paths, selection, "Escape closes the menu only");
        })
        .unwrap();
    // Draw the window without the menu, which covered the row.
    window.draw(cx).clear(cx);
    test_right_click(row, window, cx);
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, _| assert!(this.context_menu.is_some(), "a second right click opens the menu again"))
        .unwrap();
    if crate::demo::recording() {
        crate::demo::frame(window, 1500, Some(row));
    }
    let entry = entity
        .update(cx, |this, _| {
            let entry = this.test.points[&format!("menu:{label}")];
            assert!(this.scene_pane.contains(&entry), "the menu stays inside the tree");
            entry
        })
        .unwrap();
    crate::run_test_input(crate::TestInput::Click(entry), window, cx);
    entity
        .update(cx, |this, _| assert!(this.context_menu.is_none(), "choosing an entry closes the menu"))
        .unwrap();
    println!("TREE MENU PASS");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_stays_inside_its_pane() {
        // Room after the pointer: the menu opens at the pointer.
        assert_eq!(clamp(130., 100., 300., 50.), 30.);
        // Too close to the end: it moves back to end at the pane's edge.
        assert_eq!(clamp(390., 100., 300., 50.), 250.);
        // A pane smaller than the menu: it starts at the pane's start.
        assert_eq!(clamp(120., 100., 30., 50.), 0.);
        assert_eq!(height(TREE), 2. * PADDING + 17. * ROW + 4. * SEPARATOR);
    }
}
