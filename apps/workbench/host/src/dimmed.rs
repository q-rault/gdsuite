//! The native 3D view covers all that the window draws. Under a dialog, it is
//! dimmed like the rest, and a hole in it lets the dialog show.

use crate::system::{Layer, cut};
use gpui::{Bounds, Pixels};

/// Dims the view around a dialog, or shows it whole again. Both are places in the window.
pub(crate) fn dim(layer: &Layer, view: Bounds<Pixels>, dialog: Option<Bounds<Pixels>>) {
    cut(layer, view, dialog.map(|dialog| (dialog, Cover::Dialog)));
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
    /// Whether something floats over the panels in this frame.
    fn floating(&self) -> bool {
        self.external.asked.is_some() || self.node_classes.dialog.is_some() || self.sprites.cutter.is_some() || self.tree_tools.renaming.is_some() || self.workspace_controls.floats()
    }

    /// The view is whole again when nothing floats over it any more.
    pub(crate) fn uncover_view(&mut self) {
        if self.covered && !self.floating() {
            self.covered = false;
            dim(&self.layer, self.view, None);
            crate::demo::set_cover(None);
        }
    }

    /// Lets what fills its parent show over the 3D view.
    pub(crate) fn cover(&self, cover: Cover, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement + use<> {
        use gpui::Styled;
        let entity = cx.entity();
        gpui::canvas(
            move |bounds, _, cx| {
                entity.update(cx, |this, _| {
                    this.covered = true;
                    cut(&this.layer, this.view, Some((bounds, cover)));
                    crate::demo::set_cover(Some((bounds, cover)));
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}
