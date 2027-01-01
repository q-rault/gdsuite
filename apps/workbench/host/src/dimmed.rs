//! The native 3D view covers all that the window draws. Under a dialog, it is
//! dimmed like the rest, and a hole in it lets the dialog show.

use crate::layout::Panel;
use crate::system::{Layer, cut};
use gpui::{Bounds, Pixels};

/// Dims the view around a dialog, or shows it whole again. Both are places in the window.
pub(crate) fn dim(layer: &Layer, view: Bounds<Pixels>, dialog: Option<Bounds<Pixels>>) {
    cut(layer, view, dialog.map(|dialog| (dialog, Cover::Dialog)));
}

/// Whether a menu leaves the only hole of the view to the card of a proposal: beside the view, it needs none.
fn leaves_hole(view: Bounds<Pixels>, menu: Bounds<Pixels>, cover: Cover, card: bool) -> bool {
    card && cover == Cover::Menu && !menu.intersects(&view)
}

/// What floats over the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cover {
    /// It waits for an answer: the view is dimmed around it.
    Dialog,
    Menu,
    /// The place where a dragged panel goes: the view shows through.
    Drop,
}

impl crate::Workbench {
    /// Whether a dialog waits for an answer.
    pub(crate) fn asking(&self) -> bool {
        self.external.asked.is_some() || self.node_classes.dialog.is_some() || self.sprites.cutter.is_some() || self.tree_tools.renaming.is_some()
    }

    /// Closes the menus that a dialog covers, and those whose panel is no
    /// longer there: a menu would show over the first, and leave its hole
    /// without the second.
    pub(crate) fn drop_menus(&mut self) {
        let asking = self.asking();
        if asking {
            self.script.trail = None;
        }
        if self.header_menu.is_some_and(|(panel, _)| asking || !self.panel_shown(panel)) {
            self.header_menu = None;
        }
        if self.workspace_controls.types.is_some_and(|panel| asking || !self.panel_shown(panel)) {
            self.workspace_controls.types = None;
        }
        if self.workspace_controls.panel_of_menu().is_some_and(|panel| asking || !self.panel_shown(panel)) {
            self.workspace_controls.close_panel_menu();
        }
        if asking || !self.panel_shown(Panel::Files) {
            self.files.menu = None;
        }
        if self.context_menu.as_ref().is_some_and(|menu| asking || !self.panel_shown(menu.panel)) {
            self.context_menu = None;
        }
        if asking || !self.panel_shown(Panel::Audio) {
            self.audio.close_menu();
        }
        for (editor, shaders) in [(Panel::Script, false), (Panel::Shader, true)] {
            if asking || !crate::theme::godot() || !self.panel_shown(editor) {
                self.script.ui_mut(shaders).menu = None;
            }
        }
    }

    /// Whether something floats over the panels in this frame.
    fn floating(&self) -> bool {
        self.asking() || self.workspace_controls.floats() || self.menu_open() || self.agent.proposal.is_some()
    }

    /// Whether a menu is open under the pointer: it may leave its panel.
    pub(crate) fn menu_open(&self) -> bool {
        self.files.menu.is_some() || self.context_menu.is_some() || self.audio.menu_open() || self.script.menu_open()
    }

    /// The view is whole again when nothing floats over it any more.
    pub(crate) fn uncover_view(&mut self) {
        if self.covered.is_some() && !self.floating() {
            self.covered = None;
            dim(&self.layer, self.view, None);
            crate::demo::set_cover(None);
        }
    }

    /// Lets its parent show over the 3D view, with the border that each of them has.
    pub(crate) fn cover(&self, cover: Cover, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement + use<> {
        use gpui::Styled;
        let entity = cx.entity();
        // An absolute child is placed inside the border.
        let border = gpui::px(if cover == Cover::Drop { 2. } else { 1. });
        gpui::canvas(
            move |bounds, _, cx| {
                entity.update(cx, |this, _| {
                    if leaves_hole(this.view, bounds, cover, this.agent.proposal.is_some()) {
                        return;
                    }
                    this.covered = Some((bounds, cover));
                    cut(&this.layer, this.view, Some((bounds, cover)));
                    crate::demo::set_cover(Some((bounds, cover)));
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset(-border)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn a_menu_beside_the_view_does_not_hide_the_card() {
        let at = |x: f32, width: f32| Bounds::new(point(px(x), px(100.)), size(px(width), px(200.)));
        let view = at(300., 600.);
        assert!(leaves_hole(view, at(50., 200.), Cover::Menu, true));
        assert!(!leaves_hole(view, at(200., 200.), Cover::Menu, true), "this menu is over the view");
        assert!(!leaves_hole(view, at(50., 200.), Cover::Dialog, true), "a dialog dims the view wherever it is");
        assert!(!leaves_hole(view, at(50., 200.), Cover::Menu, false));
    }
}
