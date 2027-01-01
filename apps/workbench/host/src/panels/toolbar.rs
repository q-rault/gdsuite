//! The bar above the panels: scene actions, tools and the layout presets.

use crate::*;
use commands::Command;

impl Workbench {
    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let path = Path::new(&self.scene);
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&self.scene);
        let name = self.new_scene_title(self.tabs.active).unwrap_or(name);
        let directory = path
            .parent()
            .and_then(Path::to_str)
            .filter(|path| !path.is_empty());
        let dirty = self.document.dirty();
        let interface = self.layout.interface();
        // Documents and Linear have their tabs over the view.
        let scenes = self.tabs.entries.len() > 1 && !interface.documents();
        div()
            .h(px(TOOLBAR))
            .flex_none()
            .w_full()
            // After the window's own buttons.
            .pl(px(86.))
            .pr_3()
            .flex()
            .items_center()
            .gap_3()
            .bg(rgb(theme::get().bar))
            .border_b_1()
            .border_color(rgb(theme::get().border))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .h_full()
                    // The title moves the window; the tabs of scenes are dragged themselves.
                    .when(!scenes, |title| {
                        title.on_mouse_down(MouseButton::Left, |event, window, _| {
                            if event.click_count == 2 { window.titlebar_double_click() } else { crate::move_window(window) }
                        })
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            // With several scenes open, their tabs replace the title.
                            .when(scenes, |row| row.child(self.tab_strip(cx)))
                            .when(!scenes, |row| {
                                row.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(theme::text(15.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(name.to_owned()),
                                )
                            })
                            .children((dirty && !scenes).then(|| {
                                div()
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .text_size(theme::text(11.))
                                    .text_color(rgb(theme::get().warning))
                                    .child(theme::dot(theme::get().warning))
                                    .child("Modifiée")
                            })),
                    )
                    .children(directory.map(|directory| {
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::text(11.))
                            .text_color(rgb(theme::get().muted))
                            .child(directory.to_owned())
                    })),
            )
            .children(interface.modern().then(|| self.space_tabs(cx)))
            .children(self.agent_button(cx))
            .child(
                theme::tool_group()
                    .child(
                        theme::icon_control(icons::ADD, self.add_palette || self.placing.is_some())
                            .id("add-node")
                            .relative()
                            .children(self.point_of("toolbar:add-node".into(), cx))
                            .tooltip(theme::hint(self.tip("Ajouter/Créer un nouveau nœud.", Command::AddNode)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.toggle_add_palette(window, cx);
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        theme::icon_action(icons::DUPLICATE, self.can_edit_structure())
                            .id("duplicate-node")
                            .relative()
                            .children(self.point_of("toolbar:duplicate-node".into(), cx))
                            .tooltip(theme::hint(self.tip("Dupliquer", Command::Duplicate)))
                            .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if !this.command_waits(Command::Duplicate, cx) {
                                    this.duplicate_selection();
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        theme::icon_action(icons::REMOVE, self.can_edit_structure())
                            .id("delete-node")
                            .relative()
                            .children(self.point_of("toolbar:delete-node".into(), cx))
                            .tooltip(theme::hint(self.tip("Supprimer nœud(s)", Command::Delete)))
                            .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if !this.command_waits(Command::Delete, cx) {
                                    this.delete_selection();
                                }
                                cx.notify();
                            }),
                        ),
                    )
            )
            .child(theme::separator())
            .child(
                theme::tool_group()
                    .child(
                        theme::icon_action(icons::UNDO, self.document.can_undo())
                            .id("undo")
                            .relative()
                            .children(self.point_of("toolbar:undo".into(), cx))
                            .tooltip(theme::hint(self.tip("Annuler", Command::Undo)))
                            .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if !this.command_waits(Command::Undo, cx) {
                                    this.history(false);
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        theme::icon_action(&format!("{}.mirrored", icons::UNDO), self.document.can_redo())
                            .id("redo")
                            .relative()
                            .children(self.point_of("toolbar:redo".into(), cx))
                            .tooltip(theme::hint(self.tip("Refaire", Command::Redo)))
                            .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if !this.command_waits(Command::Redo, cx) {
                                    this.history(true);
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        (if dirty {
                            theme::icon_primary(icons::SAVE)
                        } else {
                            theme::icon_quiet(icons::SAVE)
                        })
                        .id("save-scene")
                        .relative()
                        .children(self.point_of("toolbar:save-scene".into(), cx))
                        .tooltip(theme::hint(self.tip("Enregistrer la scène", Command::Save)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if !this.command_waits(Command::Save, cx) {
                                    this.save();
                                }
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(self.frame_buttons(cx))
    }
}
